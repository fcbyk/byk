//! 文件对象方法的补全候选：方法名、选项、来源文件与已有 key。

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::model::PathLayout;
use crate::model::Scope;
use crate::resolve::validate_filename;

use crate::builtin::file::io::path::resolve_target;
use crate::builtin::file::source::Forge;
use crate::builtin::file::spec::{HELP_FLAGS, OPTIONS, VERBS, Verb};

/// 补全方法名：`byk alias@ops.<method>` 里点之后的部分。
pub(crate) fn complete_verbs(partial: &str) -> Vec<String> {
    VERBS
        .iter()
        .map(|info| info.name)
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 补全 `byk <地址>.<方法> <args...>` 里方法之后的词。
///
/// `verb_args` 是方法之后的完整词（不含当前词），`partial` 是当前词。
pub(crate) fn complete_args(
    scope: &Scope,
    stem: &str,
    method: &str,
    verb_args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Vec<String> {
    if !validate_filename(stem) {
        return Vec::new();
    }
    let verb = if method.is_empty() {
        Verb::Help
    } else {
        match Verb::parse(method) {
            Some(verb) => verb,
            None => return Vec::new(),
        }
    };
    let arg_index = verb_args.len();

    match verb {
        Verb::Help => {
            if arg_index == 0 {
                complete_verbs(partial)
            } else {
                Vec::new()
            }
        }
        Verb::Remove | Verb::Set => {
            if arg_index == 0 && !partial.starts_with('-') {
                existing_keys(scope, stem, partial, layout)
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        Verb::Clone | Verb::Merge | Verb::Link | Verb::Init => {
            if let Some(prefixes) = source_prefix(verb, verb_args, partial, layout) {
                prefixes
            } else if let Some(sources) = source_args(verb, verb_args, partial, layout) {
                sources
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        _ => options(verb, partial).unwrap_or_default(),
    }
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
fn options(verb: Verb, partial: &str) -> Option<Vec<String>> {
    if !partial.starts_with('-') {
        return Some(Vec::new());
    }

    let mut candidates = help_flags(partial);
    for info in OPTIONS.iter().filter(|info| info.verb == verb) {
        if info.flag.starts_with(partial) {
            candidates.push(info.flag.to_string());
        }
    }
    Some(candidates)
}

/// 补全 clone/merge/link 的来源参数，以及 `init --link` 的值。
///
/// 作用域形态给别名文件候选；其他形态返回空，让 shell 回退到路径补全。
fn source_args(
    verb: Verb,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Option<Vec<String>> {
    match verb {
        Verb::Clone | Verb::Merge | Verb::Link => {
            if !args.is_empty() {
                // 源已给：交给 options 看还有没有选项；link 无选项，落下去只会得到空列表。
                return None;
            }
        }
        Verb::Init => {
            if !(args.len() == 1 && args[0] == "--link") {
                return None;
            }
        }
        _ => return None,
    }

    if partial.starts_with('-') {
        return None;
    }
    if crate::model::domain::parse(partial).is_none() {
        return Some(Vec::new());
    }
    Some(source_candidates(partial, layout))
}

/// 补全 `clone` / `merge` 的来源前缀：`git` → `github:` / `gitee:`。
///
/// 只在还没给出来源时生效。`-` 开头是选项，作用域形态与 `.` / `/` / `~` 开头交给
/// 别名与路径补全，空词则让 shell 回退到文件路径。
fn source_prefix(
    verb: Verb,
    args: &[String],
    partial: &str,
    _layout: &PathLayout,
) -> Option<Vec<String>> {
    if !matches!(verb, Verb::Clone | Verb::Merge)
        || partial.is_empty()
        || partial.starts_with(['-', '.', '/', '~'])
        || crate::model::domain::parse(partial).is_some()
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

fn existing_keys(scope: &Scope, stem: &str, partial: &str, layout: &PathLayout) -> Vec<String> {
    let Ok(path) = resolve_target(scope, stem, layout) else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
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

fn source_candidates(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = crate::model::domain::parse(partial) else {
        return Vec::new();
    };
    let typed = &partial[..partial.len() - rest.len()];

    let Some(dir) = layout.root_of(&scope) else {
        return Vec::new();
    };

    let mut candidates = alias_file_tokens(&dir, typed);
    candidates.retain(|candidate| candidate.starts_with(partial));
    candidates.sort();
    candidates.dedup();
    candidates
}

fn alias_file_tokens(dir: &Path, prefix: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let stem = name.strip_suffix(".byk.json")?;
            if stem.is_empty() || !validate_filename(stem) {
                return None;
            }
            Some(format!("{}{}", prefix, stem))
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
    use crate::builtin::file::spec::split_method;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        fs::create_dir_all(layout.alias_dir()).unwrap();
        (temp, layout)
    }

    /// 旧测试的调用形态：首词是地址（或带方法的 `地址.方法`），其余词是方法参数。
    fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Option<Vec<String>> {
        let first = args.first().map(String::as_str).unwrap_or("alias@ops");
        let (file, inline_method) = split_method(first);
        let (scope, stem) = crate::model::domain::parse(file)?;
        let rest = args.get(2..).unwrap_or(&[]);
        let (method, verb_args) = match (inline_method, args.get(1)) {
            (Some(method), _) => (method, rest),
            (None, Some(method)) => (method.as_str(), rest),
            (None, None) => ("", rest),
        };
        Some(complete_args(
            &scope, stem, method, verb_args, partial, layout,
        ))
    }

    #[test]
    fn complete_verbs_after_the_file() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["alias@ops"]), "", &layout),
            Some(vec![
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
                "link".to_string(),
                "help".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "i", &layout),
            Some(vec!["init".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "d", &layout),
            Some(vec!["destroy".to_string()])
        );
        assert_eq!(
            complete(&words(&["work@"]), "i", &layout),
            Some(vec!["init".to_string()])
        );
    }

    #[test]
    fn complete_ignores_unknown_methods() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["alias@ops.explode"]), "", &layout),
            Some(Vec::new())
        );
        // 方法之后的词没有候选
        assert_eq!(
            complete(&words(&["alias@ops.init"]), "", &layout),
            Some(Vec::new())
        );
        // `.help` 之后补方法名
        assert_eq!(
            complete(&words(&["alias@ops.help"]), "se", &layout),
            Some(vec!["set".to_string()])
        );
    }

    #[test]
    fn complete_options_per_verb() {
        let (_temp, layout) = fixture();
        let opts =
            |verb: &str, partial: &str| complete(&words(&["alias@ops", verb]), partial, &layout);

        assert_eq!(
            opts("init", "--"),
            Some(vec!["--help".to_string(), "--link".to_string()])
        );
        assert_eq!(opts("init", "--l"), Some(vec!["--link".to_string()]));
        assert_eq!(
            opts("json", "--"),
            Some(vec![
                "--help".to_string(),
                "--expand".to_string(),
                "--no-check".to_string()
            ])
        );
        assert_eq!(opts("json", "--e"), Some(vec!["--expand".to_string()]));
        assert_eq!(opts("json", "--n"), Some(vec!["--no-check".to_string()]));
        assert_eq!(
            opts("destroy", "--"),
            Some(vec!["--help".to_string(), "--yes".to_string()])
        );
        assert_eq!(
            opts("clear", "--"),
            Some(vec!["--help".to_string(), "--yes".to_string()])
        );
        assert_eq!(
            opts("set", "--"),
            Some(vec![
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
            ])
        );
        assert_eq!(
            opts("set", "--c"),
            Some(vec!["--cmd".to_string(), "--cwd".to_string()])
        );
        assert_eq!(opts("link", "--"), Some(vec!["--help".to_string()]));
        assert_eq!(opts("remove", "--"), Some(vec!["--help".to_string()]));
        assert_eq!(
            opts("clone", "-"),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
        assert_eq!(opts("clone", "--"), Some(vec!["--help".to_string()]));
        assert_eq!(opts("clone", "-g"), Some(Vec::new()));
        assert_eq!(opts("clone", "-t"), Some(Vec::new()));
        assert_eq!(opts("json", ""), Some(Vec::new()));
        assert_eq!(opts("json", "x"), Some(Vec::new()));
    }

    #[test]
    fn complete_source_args_offers_alias_files() {
        let (_temp, layout) = fixture();
        fs::write(layout.alias_dir().join("ops.byk.json"), "{}").unwrap();
        fs::write(layout.alias_dir().join("src.byk.json"), "{}").unwrap();
        fs::write(layout.alias_dir().join("bad.name.byk.json"), "{}").unwrap();

        assert_eq!(
            complete(&words(&["alias@ops", "clone"]), "alias@", &layout),
            Some(vec!["alias@ops".to_string(), "alias@src".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "merge"]), "alias@", &layout),
            Some(vec!["alias@ops".to_string(), "alias@src".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "link"]), "alias@s", &layout),
            Some(vec!["alias@src".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "init", "--link"]), "alias@", &layout),
            Some(vec!["alias@ops".to_string(), "alias@src".to_string()])
        );
    }

    #[test]
    fn complete_source_args_falls_back_to_paths() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["alias@ops", "clone"]), "./x", &layout),
            Some(Vec::new())
        );
        assert_eq!(
            complete(&words(&["alias@ops", "clone", "src"]), "", &layout),
            Some(Vec::new())
        );
        assert_eq!(
            complete(&words(&["alias@ops", "init"]), "--", &layout),
            Some(vec!["--help".to_string(), "--link".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "set"]), "work@", &layout),
            Some(Vec::new())
        );
    }

    #[test]
    fn complete_clone_source_prefixes() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["alias@ops", "clone"]), "git", &layout),
            Some(vec!["github:".to_string(), "gitee:".to_string()])
        );
        // jsdelivr / ghproxy 不是补全前缀。
        assert_eq!(
            complete(&words(&["alias@ops", "clone"]), "jsd", &layout),
            Some(Vec::new())
        );
        assert_eq!(
            complete(&words(&["alias@ops", "merge"]), "git", &layout),
            Some(vec!["github:".to_string(), "gitee:".to_string()])
        );
        // 来源已给就不再补前缀
        assert_eq!(
            complete(&words(&["alias@ops", "clone", "github:a/b"]), "j", &layout),
            Some(Vec::new())
        );
        assert_eq!(
            complete(&words(&["alias@ops", "clone"]), "ta", &layout),
            Some(vec!["tap:".to_string()])
        );
        // 其他命令没有前缀补全
        assert_eq!(
            complete(&words(&["alias@ops", "link"]), "git", &layout),
            Some(Vec::new())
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
            complete(&words(&["alias@ops", "remove"]), "", &layout),
            Some(vec![
                "-ignored".to_string(),
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "remove"]), "web.", &layout),
            Some(vec!["web.deploy".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "remove", "build"]), "", &layout),
            Some(Vec::new())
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
            complete(&words(&["alias@ops", "remove"]), "", &layout),
            Some(Vec::new())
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
            complete(&words(&["alias@ops", "set"]), "", &layout),
            Some(vec![
                "-ignored".to_string(),
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "set"]), "web.", &layout),
            Some(vec!["web.deploy".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops", "set"]), "--", &layout),
            Some(vec![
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
            ])
        );
    }

    #[test]
    fn complete_invalid_stem_is_empty() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["alias@a/b"]), "", &layout),
            Some(Vec::new())
        );
    }
}
