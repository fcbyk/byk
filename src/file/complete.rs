//! 文件命令的补全候选：动词、选项、来源前缀与已有 key。
//!
//! `alias.file <path> ...` 与 `ref.<name>.<command>` / `alias.anon.<command>` 共用。

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::file::io::path::Target;
use crate::file::source::Forge;
use crate::file::spec::{
    HELP_FLAGS, OPTIONS, VERBS, Verb, describe_option, describe_verb, option_flag,
};
use crate::model::PathLayout;
use crate::resolve::validate_filename;

/// 补全 `byk alias.file <path> ...` 目标之后的词。
///
/// `args` 是目标之后的完整词（不含当前词），`partial` 是当前词。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some(target_spec) = args.first() else {
        return Vec::new();
    };
    let Ok(path) = crate::resolve::locate_target_file(target_spec) else {
        return Vec::new();
    };
    let rest = &args[1..];
    if rest.is_empty() {
        if partial.starts_with('-') {
            return help_flags(partial);
        }
        return verb_candidates(partial);
    }
    let Some(verb) = Verb::parse(&rest[0]) else {
        return Vec::new();
    };
    complete_verb(verb, &path, &rest[1..], partial, layout)
}

/// 已知动词与目标路径时的参数补全（`ref.<name>.<command>` 也走这里）。
pub(crate) fn complete_verb(
    verb: Verb,
    target: &Path,
    verb_args: &[String],
    partial: &str,
    _layout: &PathLayout,
) -> Vec<String> {
    match verb {
        Verb::Help => Vec::new(),
        Verb::Remove | Verb::Set => {
            if verb_args.is_empty() && !partial.starts_with('-') {
                existing_keys(target, partial)
            } else {
                options(verb, partial)
            }
        }
        Verb::Clone | Verb::Merge | Verb::Link | Verb::Init => {
            if let Some(prefixes) = source_prefix(verb, verb_args, partial) {
                prefixes
            } else {
                options(verb, partial)
            }
        }
        _ => options(verb, partial),
    }
}

/// 补全别名基础目录里已存在的别名文件 stem；匿名文件显示为 `.`。
pub(crate) fn complete_base_stems(partial: &str, layout: &PathLayout) -> Vec<String> {
    let mut candidates = alias_file_tokens(&layout.alias_dir());
    candidates.retain(|candidate| candidate.starts_with(partial));
    candidates.sort();
    candidates.dedup();
    candidates
}

fn verb_candidates(partial: &str) -> Vec<String> {
    VERBS
        .iter()
        .map(|info| info.name)
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// `-h` / `--help` 是每个命令都有的帮助开关。
fn help_flags(partial: &str) -> Vec<String> {
    HELP_FLAGS
        .iter()
        .filter(|flag| flag.starts_with(partial))
        .map(|flag| (*flag).to_string())
        .collect()
}

/// 补全命令后面的选项；非选项位置没有候选。
fn options(verb: Verb, partial: &str) -> Vec<String> {
    if !partial.starts_with('-') {
        return Vec::new();
    }

    let mut candidates = help_flags(partial);
    for info in OPTIONS.iter().filter(|info| info.verb == verb) {
        let flag = option_flag(info);
        if flag.starts_with(partial) {
            candidates.push(flag.to_string());
        }
    }
    candidates
}

/// 补全说明：本命令的动词或选项。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    describe_verb(candidate).or_else(|| describe_option(candidate))
}

/// 目标补全的描述：base 目录里对应别名文件的展示路径。
pub(crate) fn describe_target(candidate: &str, layout: &PathLayout) -> Option<String> {
    let stem = match candidate {
        "." => "",
        other if !other.is_empty() && !other.starts_with('-') && validate_filename(other) => other,
        _ => return None,
    };
    let path = Target::for_stem(layout, stem).path;
    Some(crate::utils::path::display_path(&path))
}

/// 补全 `clone` / `merge` 的来源前缀：`git` → `github:` / `gitee:`。
///
/// 只在还没给出来源时生效；本地路径交给 shell 原生文件补全。
fn source_prefix(verb: Verb, args: &[String], partial: &str) -> Option<Vec<String>> {
    if !matches!(verb, Verb::Clone | Verb::Merge)
        || partial.is_empty()
        || partial.starts_with(['-', '.', '/', '~'])
    {
        return None;
    }
    if !args.is_empty() {
        return None;
    }

    let mut names: Vec<&str> = Forge::NAMES.to_vec();
    names.push("tap");
    let candidates: Vec<String> = names
        .iter()
        .filter(|name| name.starts_with(partial))
        .map(|name| format!("{name}:"))
        .collect();
    (!candidates.is_empty()).then_some(candidates)
}

fn existing_keys(target: &Path, partial: &str) -> Vec<String> {
    let Ok(text) = fs::read_to_string(target) else {
        return Vec::new();
    };
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };

    let mut keys = Vec::new();
    collect_alias_keys(&object, "", &mut keys);
    keys.into_iter()
        .filter(|key| key.starts_with(partial))
        .collect()
}

fn alias_file_tokens(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let stem = name.strip_suffix(".byk.json")?;
            if stem.is_empty() {
                return Some(".".to_string());
            }
            validate_filename(stem).then(|| stem.to_string())
        })
        .collect()
}

fn collect_alias_keys(object: &Map<String, Value>, prefix: &str, out: &mut Vec<String>) {
    for (key, value) in object {
        if crate::resolve::is_metadata_key(key) {
            continue;
        }
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{}.{}", prefix, key)
        };
        match value {
            Value::Object(inner) => {
                out.push(path.clone());
                collect_alias_keys(inner, &path, out);
            }
            Value::String(_) | Value::Bool(_) => out.push(path),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        fs::create_dir_all(layout.alias_dir()).unwrap();
        (temp, layout)
    }

    fn ops(layout: &PathLayout) -> String {
        layout
            .alias_dir()
            .join("ops.byk.json")
            .to_str()
            .unwrap()
            .to_string()
    }

    fn complete_ops(rest: &[&str], partial: &str, layout: &PathLayout) -> Vec<String> {
        let mut args = vec![ops(layout)];
        args.extend(words(rest));
        complete(&args, partial, layout)
    }

    #[test]
    fn complete_targets_from_the_base_directory() {
        let (_temp, layout) = fixture();
        fs::write(layout.alias_dir().join("release.byk.json"), "{}").unwrap();
        fs::write(layout.alias_dir().join(".byk.json"), "{}").unwrap();

        assert_eq!(
            complete_base_stems("", &layout),
            vec![".".to_string(), "release".to_string()]
        );
        assert_eq!(
            complete_base_stems("r", &layout),
            vec!["release".to_string()]
        );
        assert_eq!(complete_base_stems("c", &layout), Vec::<String>::new());
        assert_eq!(complete_base_stems("nope", &layout), Vec::<String>::new());
    }

    #[test]
    fn complete_verbs_after_the_target() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete_ops(&[], "", &layout),
            vec![
                "init".to_string(),
                "destroy".to_string(),
                "clear".to_string(),
                "set".to_string(),
                "remove".to_string(),
                "json".to_string(),
                "path".to_string(),
                "rename".to_string(),
                "clone".to_string(),
                "merge".to_string(),
                "link".to_string()
            ]
        );
        assert_eq!(complete_ops(&[], "i", &layout), vec!["init".to_string()]);
        assert_eq!(complete_ops(&[], "d", &layout), vec!["destroy".to_string()]);
        assert_eq!(complete_ops(&[], "--", &layout), vec!["--help".to_string()]);
        assert_eq!(
            complete_ops(&[], "-", &layout),
            vec!["--help".to_string(), "-h".to_string()]
        );
    }

    #[test]
    fn complete_ignores_unknown_verbs() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete_ops(&["explode"], "", &layout),
            Vec::<String>::new()
        );
    }

    #[test]
    fn complete_options_per_verb() {
        let (_temp, layout) = fixture();
        let opts = |verb: &str, partial: &str| complete_ops(&[verb], partial, &layout);

        assert_eq!(
            opts("init", "--"),
            vec!["--help".to_string(), "--link".to_string()]
        );
        assert_eq!(opts("init", "--l"), vec!["--link".to_string()]);
        assert_eq!(
            opts("json", "--"),
            vec![
                "--help".to_string(),
                "--expand".to_string(),
                "--no-check".to_string()
            ]
        );
        assert_eq!(opts("json", "--e"), vec!["--expand".to_string()]);
        assert_eq!(opts("json", "--n"), vec!["--no-check".to_string()]);
        assert_eq!(
            opts("destroy", "--"),
            vec!["--help".to_string(), "--yes".to_string()]
        );
        assert_eq!(
            opts("clear", "--"),
            vec!["--help".to_string(), "--yes".to_string()]
        );
        assert_eq!(
            opts("set", "--"),
            vec![
                "--help".to_string(),
                "--cmd".to_string(),
                "--cwd".to_string(),
                "--mode".to_string(),
                "--desc".to_string(),
                "--recursive".to_string(),
                "--no-recursive".to_string(),
                "--private".to_string(),
                "--no-private".to_string(),
                "--unset".to_string(),
                "--paths".to_string()
            ]
        );
        assert_eq!(
            opts("set", "--c"),
            vec!["--cmd".to_string(), "--cwd".to_string()]
        );
        assert_eq!(opts("link", "--"), vec!["--help".to_string()]);
        assert_eq!(opts("remove", "--"), vec!["--help".to_string()]);
        assert_eq!(
            opts("clone", "-"),
            vec!["--help".to_string(), "-h".to_string()]
        );
        assert_eq!(opts("clone", "--"), vec!["--help".to_string()]);
        assert_eq!(opts("clone", "-g"), Vec::<String>::new());
        assert_eq!(opts("clone", "-t"), Vec::<String>::new());
        assert_eq!(opts("json", ""), Vec::<String>::new());
        assert_eq!(opts("json", "x"), Vec::<String>::new());
    }

    #[test]
    fn source_args_fall_back_to_paths() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete_ops(&["clone"], "./x", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete_ops(&["clone"], "alias@", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete_ops(&["clone", "src"], "", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete_ops(&["init"], "--", &layout),
            vec!["--help".to_string(), "--link".to_string()]
        );
        assert_eq!(
            complete_ops(&["set"], "work@", &layout),
            Vec::<String>::new()
        );
    }

    #[test]
    fn complete_clone_source_prefixes() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete_ops(&["clone"], "git", &layout),
            vec!["github:".to_string(), "gitee:".to_string()]
        );
        assert_eq!(
            complete_ops(&["clone"], "jsd", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete_ops(&["merge"], "git", &layout),
            vec!["github:".to_string(), "gitee:".to_string()]
        );
        assert_eq!(
            complete_ops(&["clone", "github:a/b"], "j", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete_ops(&["clone"], "ta", &layout),
            vec!["tap:".to_string()]
        );
        assert_eq!(
            complete_ops(&["link"], "git", &layout),
            Vec::<String>::new()
        );
    }

    #[test]
    fn complete_remove_args_lists_keys_and_groups() {
        let (_temp, layout) = fixture();
        fs::write(
            layout.alias_dir().join("ops.byk.json"),
            r#"{"build":"echo hi","web":{"--cwd":".","deploy":"echo d"},"-ignored":"x"}"#,
        )
        .unwrap();

        assert_eq!(
            complete_ops(&["remove"], "", &layout),
            vec![
                "-ignored".to_string(),
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            complete_ops(&["remove"], "web.", &layout),
            vec!["web.deploy".to_string()]
        );
        assert_eq!(
            complete_ops(&["remove", "build"], "", &layout),
            Vec::<String>::new()
        );
    }

    #[test]
    fn complete_remove_args_skips_link_files() {
        let (_temp, layout) = fixture();
        fs::write(
            layout.alias_dir().join("ops.byk.json"),
            r#""shared.byk.json""#,
        )
        .unwrap();

        assert_eq!(complete_ops(&["remove"], "", &layout), Vec::<String>::new());
    }

    #[test]
    fn complete_set_args_lists_existing_keys() {
        let (_temp, layout) = fixture();
        fs::write(
            layout.alias_dir().join("ops.byk.json"),
            r#"{"build":"echo hi","web":{"--cwd":".","deploy":"echo d"},"-ignored":"x"}"#,
        )
        .unwrap();

        assert_eq!(
            complete_ops(&["set"], "", &layout),
            vec![
                "-ignored".to_string(),
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            complete_ops(&["set"], "web.", &layout),
            vec!["web.deploy".to_string()]
        );
        assert_eq!(
            complete_ops(&["set"], "--", &layout),
            vec![
                "--help".to_string(),
                "--cmd".to_string(),
                "--cwd".to_string(),
                "--mode".to_string(),
                "--desc".to_string(),
                "--recursive".to_string(),
                "--no-recursive".to_string(),
                "--private".to_string(),
                "--no-private".to_string(),
                "--unset".to_string(),
                "--paths".to_string()
            ]
        );
    }
}
