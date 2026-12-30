//! `byk alias.file` 的补全候选：目标、动词、选项、来源前缀与已有 key。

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

/// 补全 `byk alias.file <target> ...`。
///
/// `args` 是 `file` 之后的完整词（不含当前词），`partial` 是当前词。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    // 还没给目标：补 base 目录里已有的别名文件 stem
    let Some(token) = args.first() else {
        return complete_targets(partial, layout);
    };

    let stem = match token.as_str() {
        "." => "",
        other if !other.is_empty() && !other.starts_with('-') && validate_filename(other) => other,
        _ => return Vec::new(),
    };

    // 刚敲完目标：补动词；`-` 开头则补帮助开关
    if args.len() == 1 {
        if partial.starts_with('-') {
            return help_flags(partial);
        }
        return verb_candidates(partial);
    }

    let verb = match Verb::parse(&args[1]) {
        Some(verb) => verb,
        None => return Vec::new(),
    };
    let verb_args = &args[2..];
    let arg_index = verb_args.len();

    match verb {
        Verb::Help => Vec::new(),
        Verb::Remove | Verb::Set => {
            if arg_index == 0 && !partial.starts_with('-') {
                existing_keys(stem, partial, layout)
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

/// 补全 base 目录里已存在的别名文件 stem；匿名文件显示为 `.`。
fn complete_targets(partial: &str, layout: &PathLayout) -> Vec<String> {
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

/// 目标补全的描述：对应的别名文件展示路径。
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

fn existing_keys(stem: &str, partial: &str, layout: &PathLayout) -> Vec<String> {
    let target = Target::for_stem(layout, stem);
    let Ok(text) = fs::read_to_string(&target.path) else {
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

    #[test]
    fn complete_targets_from_the_base_directory() {
        let (_temp, layout) = fixture();
        fs::write(layout.alias_dir().join("release.byk.json"), "{}").unwrap();
        fs::write(layout.alias_dir().join(".byk.json"), "{}").unwrap();

        assert_eq!(
            complete(&words(&[]), "", &layout),
            vec![".".to_string(), "release".to_string()]
        );
        assert_eq!(
            complete(&words(&[]), "r", &layout),
            vec!["release".to_string()]
        );
        assert_eq!(complete(&words(&[]), "c", &layout), Vec::<String>::new());
        assert_eq!(complete(&words(&[]), "nope", &layout), Vec::<String>::new());
    }

    #[test]
    fn complete_verbs_after_the_target() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["ops"]), "", &layout),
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
        assert_eq!(
            complete(&words(&["ops"]), "i", &layout),
            vec!["init".to_string()]
        );
        assert_eq!(
            complete(&words(&["ops"]), "d", &layout),
            vec!["destroy".to_string()]
        );
        assert_eq!(
            complete(&words(&["."]), "i", &layout),
            vec!["init".to_string()]
        );
        assert_eq!(
            complete(&words(&["ops"]), "--", &layout),
            vec!["--help".to_string()]
        );
        assert_eq!(
            complete(&words(&["ops"]), "-", &layout),
            vec!["--help".to_string(), "-h".to_string()]
        );
    }

    #[test]
    fn complete_ignores_invalid_targets_and_unknown_verbs() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["ops.init"]), "", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["ops", "explode"]), "", &layout),
            Vec::<String>::new()
        );
    }

    #[test]
    fn complete_options_per_verb() {
        let (_temp, layout) = fixture();
        let opts = |verb: &str, partial: &str| complete(&words(&["ops", verb]), partial, &layout);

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
            complete(&words(&["ops", "clone"]), "./x", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["ops", "clone"]), "alias@", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["ops", "clone", "src"]), "", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["ops", "init"]), "--", &layout),
            vec!["--help".to_string(), "--link".to_string()]
        );
        assert_eq!(
            complete(&words(&["ops", "set"]), "work@", &layout),
            Vec::<String>::new()
        );
    }

    #[test]
    fn complete_clone_source_prefixes() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["ops", "clone"]), "git", &layout),
            vec!["github:".to_string(), "gitee:".to_string()]
        );
        // jsdelivr / ghproxy 不是补全前缀。
        assert_eq!(
            complete(&words(&["ops", "clone"]), "jsd", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["ops", "merge"]), "git", &layout),
            vec!["github:".to_string(), "gitee:".to_string()]
        );
        // 来源已给就不再补前缀
        assert_eq!(
            complete(&words(&["ops", "clone", "github:a/b"]), "j", &layout),
            Vec::<String>::new()
        );
        assert_eq!(
            complete(&words(&["ops", "clone"]), "ta", &layout),
            vec!["tap:".to_string()]
        );
        // 其他命令没有前缀补全
        assert_eq!(
            complete(&words(&["ops", "link"]), "git", &layout),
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
            complete(&words(&["ops", "remove"]), "", &layout),
            vec![
                "-ignored".to_string(),
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            complete(&words(&["ops", "remove"]), "web.", &layout),
            vec!["web.deploy".to_string()]
        );
        assert_eq!(
            complete(&words(&["ops", "remove", "build"]), "", &layout),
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

        assert_eq!(
            complete(&words(&["ops", "remove"]), "", &layout),
            Vec::<String>::new()
        );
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
            complete(&words(&["ops", "set"]), "", &layout),
            vec![
                "-ignored".to_string(),
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            complete(&words(&["ops", "set"]), "web.", &layout),
            vec!["web.deploy".to_string()]
        );
        assert_eq!(
            complete(&words(&["ops", "set"]), "--", &layout),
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

    #[test]
    fn complete_invalid_stem_is_empty() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["a/b"]), "", &layout),
            Vec::<String>::new()
        );
    }
}
