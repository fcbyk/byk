//! 文件命令的补全候选：动词、选项、来源文件与已有 key。

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::model::{PathLayout, Scope};
use crate::resolve::validate_filename;

use crate::filecmd::io::path::resolve_target;
use crate::filecmd::source::Forge;
use crate::filecmd::spec::subcommand_names;
use crate::filecmd::spec::{HELP_FLAGS, OPTION_ALIASES, OPTIONS, VERBS, Verb, split_head};

/// 补全结果：候选列表 + 候选描述。
pub(crate) struct FileCompletion {
    pub(crate) candidates: Vec<String>,
    pub(crate) descriptions: HashMap<String, String>,
}

impl FileCompletion {
    fn new(candidates: Vec<String>) -> Self {
        FileCompletion {
            candidates,
            descriptions: HashMap::new(),
        }
    }
}

/// 地址之后那个位置放什么。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Second {
    /// `- file <地址>`：第二个词是文件命令的动词
    Verb,
    /// `byk <地址>`：第二个词起都是文件内的别名路径
    Key,
}

/// 补全 `<地址> ...`。
///
/// `prev` 是光标前的完整词，`partial` 是当前词。返回 `None` 表示第一个词
/// 不是别名文件地址，调用方继续按别名补全。
#[cfg(test)]
pub(crate) fn complete(prev: &[String], partial: &str, layout: &PathLayout) -> Option<Vec<String>> {
    complete_full(prev, partial, layout, Second::Verb).map(|result| result.candidates)
}

/// 与 [`complete`] 相同，但附带候选描述，并声明第二个词该按什么解释。
pub(crate) fn complete_full(
    prev: &[String],
    partial: &str,
    layout: &PathLayout,
    second: Second,
) -> Option<FileCompletion> {
    let (scope, stem) = split_head(layout, prev.first()?)?;
    if !validate_filename(stem) {
        return Some(FileCompletion::new(Vec::new()));
    }

    // 刚敲完地址：`- file` 之后补动词，文件空间里补这个文件的别名 key
    if prev.len() == 1 {
        if partial.starts_with('-') && second == Second::Verb {
            return Some(FileCompletion::new(help_flags(partial)));
        }
        let candidates = match second {
            Second::Verb => verb_candidates(partial),
            Second::Key => path_candidates(layout, &scope, stem, &[], partial),
        };
        return Some(FileCompletion::new(candidates));
    }

    // 文件空间里第二个词是路径段；`- file` 里不是动词就说明写错了，不给候选
    let verb = match (second, Verb::parse(&prev[1])) {
        (Second::Verb, Some(verb)) => verb,
        (Second::Verb, None) => return Some(FileCompletion::new(Vec::new())),
        (Second::Key, _) => {
            return Some(FileCompletion::new(path_candidates(
                layout,
                &scope,
                stem,
                &prev[1..],
                partial,
            )));
        }
    };
    let args = &prev[2..];
    let arg_index = args.len();

    let candidates = match verb {
        Verb::Help => Vec::new(),
        Verb::Deps => {
            if arg_index == 0 && !partial.starts_with('-') {
                subcommand_candidates(partial)
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        Verb::Add => {
            if let Some(prefixes) = source_prefix(verb, args, partial, layout) {
                prefixes
            } else if let Some(sources) = source_args(verb, args, partial, layout) {
                sources
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        Verb::Remove => {
            if arg_index == 0 && !partial.starts_with('-') {
                existing_keys(&scope, stem, partial, layout)
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        Verb::Set => {
            if arg_index == 0 && !partial.starts_with('-') {
                existing_keys(&scope, stem, partial, layout)
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        Verb::Clone | Verb::Merge | Verb::Link | Verb::Init => {
            if let Some(prefixes) = source_prefix(verb, args, partial, layout) {
                prefixes
            } else if let Some(sources) = source_args(verb, args, partial, layout) {
                sources
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        _ => options(verb, partial).unwrap_or_default(),
    };

    Some(FileCompletion::new(candidates))
}

fn verb_candidates(partial: &str) -> Vec<String> {
    VERBS
        .iter()
        .map(|info| info.name)
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// `-h` / `--help` 是每个文件命令都有的帮助开关。
fn help_flags(partial: &str) -> Vec<String> {
    HELP_FLAGS
        .iter()
        .filter(|flag| flag.starts_with(partial))
        .map(|flag| (*flag).to_string())
        .collect()
}

fn subcommand_candidates(partial: &str) -> Vec<String> {
    subcommand_names()
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 补全文件命令后面的选项；非选项位置没有候选。
fn options(verb: Verb, partial: &str) -> Option<Vec<String>> {
    if !partial.starts_with('-') {
        return Some(Vec::new());
    }

    let mut candidates = help_flags(partial);
    for info in OPTIONS.iter().filter(|info| info.verb == verb) {
        for (alias, flag) in OPTION_ALIASES {
            if *flag == info.flag && alias.starts_with(partial) {
                candidates.push((*alias).to_string());
            }
        }
        if info.flag.starts_with(partial) {
            candidates.push(info.flag.to_string());
        }
    }
    Some(candidates)
}

/// 补全 add/clone/merge/link 的来源参数，以及 `init --link` 的值。
///
/// 作用域形态给别名文件候选；其他形态返回空，让 shell 回退到路径补全。
fn source_args(
    verb: Verb,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Option<Vec<String>> {
    match verb {
        Verb::Add | Verb::Clone | Verb::Merge | Verb::Link => {
            if !args.is_empty() {
                // 源已给：clone 还能补 `-d`/`--deps`，交给 options；
                // link 无选项，落下去也只会得到空列表。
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
    if layout.domains().parse(partial).is_none() {
        return Some(Vec::new());
    }
    Some(source_candidates(partial, layout))
}

/// 补全 `add` / `clone` / `merge` 的来源前缀：`git` → `github:` / `gitee:`。
///
/// 只在还没给出来源时生效。`-` 开头是选项，作用域形态与 `.` / `/` / `~` 开头交给
/// 别名与路径补全，空词则让 shell 回退到文件路径。
fn source_prefix(
    verb: Verb,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Option<Vec<String>> {
    if !matches!(verb, Verb::Add | Verb::Clone | Verb::Merge)
        || partial.is_empty()
        || partial.starts_with(['-', '.', '/', '~'])
        || layout.domains().parse(partial).is_some()
    {
        return None;
    }
    // `-d` 之外还有词，说明来源已经给过（或 `-t` 正在取它的值）
    if args.iter().any(|arg| arg != "-d" && arg != "--deps") {
        return None;
    }

    let candidates: Vec<String> = Forge::NAMES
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

/// 文件内路径的补全：`alias@ops dev <TAB>` 补 `dev` 这一层的子别名。
fn path_candidates(
    layout: &PathLayout,
    scope: &Scope,
    stem: &str,
    path: &[String],
    partial: &str,
) -> Vec<String> {
    let file_key = crate::model::build_file_key(stem, scope);
    let Ok(file) = crate::resolve::load_file_by_key(layout, &file_key) else {
        return Vec::new();
    };
    match crate::resolve::resolve_file_path(&file, path) {
        Ok(crate::resolve::FilePathTarget::Group { children, .. }) => {
            let mut candidates: Vec<String> = children
                .keys()
                .filter(|key| key.starts_with(partial))
                .cloned()
                .collect();
            candidates.sort();
            candidates
        }
        _ => Vec::new(),
    }
}

fn source_candidates(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = layout.domains().parse(partial) else {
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
        if key.starts_with('$') {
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
    fn complete_verbs_at_second_word() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["alias@ops"]), "", &layout),
            Some(vec![
                "init".to_string(),
                "destroy".to_string(),
                "clear".to_string(),
                "set".to_string(),
                "add".to_string(),
                "remove".to_string(),
                "json".to_string(),
                "path".to_string(),
                "rename".to_string(),
                "clone".to_string(),
                "merge".to_string(),
                "link".to_string(),
                "deps".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "i", &layout),
            Some(vec!["init".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "d", &layout),
            Some(vec!["destroy".to_string(), "deps".to_string()])
        );
        assert_eq!(
            complete(&words(&["work@"]), "i", &layout),
            Some(vec!["init".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "--", &layout),
            Some(vec!["--help".to_string()])
        );
        assert_eq!(
            complete(&words(&["alias@ops"]), "-", &layout),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
    }

    #[test]
    fn complete_ignores_precise_alias_and_flags() {
        let (_temp, layout) = fixture();
        assert_eq!(complete(&words(&["alias@ops.init"]), "", &layout), None);
        assert_eq!(complete(&words(&["ops"]), "i", &layout), None);
        assert_eq!(
            complete(&words(&["alias@ops", "explode"]), "", &layout),
            Some(Vec::new())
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
            opts("add", "--"),
            Some(vec![
                "--help".to_string(),
                "--as".to_string(),
                "--desc".to_string()
            ])
        );
        assert_eq!(opts("add", "--a"), Some(vec!["--as".to_string()]));
        assert_eq!(
            opts("clone", "-"),
            Some(vec![
                "--help".to_string(),
                "-h".to_string(),
                "-t".to_string(),
                "--tap".to_string(),
                "-d".to_string(),
                "--deps".to_string()
            ])
        );
        assert_eq!(
            opts("clone", "--"),
            Some(vec![
                "--help".to_string(),
                "--tap".to_string(),
                "--deps".to_string()
            ])
        );
        assert_eq!(opts("clone", "-g"), Some(Vec::new()));
        assert_eq!(opts("clone", "-t"), Some(vec!["-t".to_string()]));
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
        // `-t` 的取值是路由 spec，不是前缀
        assert_eq!(
            complete(&words(&["alias@ops", "clone", "-t"]), "a", &layout),
            Some(Vec::new())
        );
        // `-d` 不占用来源位置
        assert_eq!(
            complete(&words(&["alias@ops", "clone", "-d"]), "gith", &layout),
            Some(vec!["github:".to_string()])
        );
        // 其他命令没有前缀补全
        assert_eq!(
            complete(&words(&["alias@ops", "link"]), "git", &layout),
            Some(Vec::new())
        );
    }

    #[test]
    fn complete_add_source_and_options() {
        let (_temp, layout) = fixture();
        // 没有来源时，空词回退给 shell 的路径补全
        assert_eq!(
            complete(&words(&["alias@ops", "add"]), "", &layout),
            Some(Vec::new())
        );
        // 前缀糖：`git` → `github:` / `gitee:`
        assert_eq!(
            complete(&words(&["alias@ops", "add"]), "git", &layout),
            Some(vec!["github:".to_string(), "gitee:".to_string()])
        );
        // 来源已给，补选项
        assert_eq!(
            complete(&words(&["alias@ops", "add", "x.py"]), "--", &layout),
            Some(vec![
                "--help".to_string(),
                "--as".to_string(),
                "--desc".to_string()
            ])
        );
    }

    #[test]
    fn complete_remove_args_lists_keys_and_groups() {
        let (_temp, layout) = fixture();
        fs::write(
            layout.alias_dir().join("ops.byk.json"),
            r#"{"build":"echo hi","web":{"$cwd":".","deploy":"echo d"},"$ignored":"x"}"#,
        )
        .unwrap();

        assert_eq!(
            complete(&words(&["alias@ops", "remove"]), "", &layout),
            Some(vec![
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
            r#"["shared.byk.json"]"#,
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
            r#"{"build":"echo hi","web":{"$cwd":".","deploy":"echo d"},"$ignored":"x"}"#,
        )
        .unwrap();

        assert_eq!(
            complete(&words(&["alias@ops", "set"]), "", &layout),
            Some(vec![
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
