//! `byk file` 的补全候选：目标、动词、选项、来源文件、已有 key 与设置地址。

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::builtin::file::{config, shell, tap};
use crate::model::PathLayout;
use crate::model::Scope;
use crate::model::config::schema;
use crate::resolve::validate_filename;

use crate::builtin::file::io::path::resolve_target;
use crate::builtin::file::source::Forge;
use crate::builtin::file::spec::{
    HELP_FLAGS, OPTION_ALIASES, OPTIONS, SPECIAL, Special, VERBS, Verb, special, split_head,
    subcommand_names,
};
use crate::completion::address::complete_address;

/// 补全 `byk file <target> ...`。
///
/// `args` 是 `file` 之后的完整词（不含当前词），`partial` 是当前词。
/// 返回 `None` 表示这些词不归 `file` 解释，调用方继续按别名补全。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Option<Vec<String>> {
    // 还没给目标：补文件地址，以及 `config` / `shell`
    let Some(token) = args.first() else {
        return Some(target_tokens(partial, layout));
    };

    if let Some(special) = special(token) {
        return Some(special_args(special, &args[1..], partial, layout));
    }

    let (scope, stem) = split_head(layout, token)?;
    if !validate_filename(stem) {
        return Some(Vec::new());
    }

    // 刚敲完文件地址：补动词；`-` 开头则补帮助开关
    if args.len() == 1 {
        if partial.starts_with('-') {
            return Some(help_flags(partial));
        }
        return Some(verb_candidates(partial));
    }

    let verb = match Verb::parse(&args[1]) {
        Some(verb) => verb,
        None => return Some(Vec::new()),
    };
    let verb_args = &args[2..];
    let arg_index = verb_args.len();

    let candidates = match verb {
        Verb::Help => Vec::new(),
        Verb::Deps => {
            if arg_index == 0 && !partial.starts_with('-') {
                subcommand_candidates(partial)
            } else {
                options(verb, partial).unwrap_or_default()
            }
        }
        Verb::Remove | Verb::Set => {
            if arg_index == 0 && !partial.starts_with('-') {
                existing_keys(&scope, stem, partial, layout)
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
    };

    Some(candidates)
}

/// 目标候选：文件地址补到 `@` 为止，后面跟上 `config` / `shell`。
fn target_tokens(partial: &str, layout: &PathLayout) -> Vec<String> {
    let mut tokens = complete_address(partial, layout);
    tokens.extend(
        SPECIAL
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| name.starts_with(partial))
            .map(str::to_string),
    );
    tokens
}

fn verb_candidates(partial: &str) -> Vec<String> {
    VERBS
        .iter()
        .map(|info| info.name)
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

fn subcommand_candidates(partial: &str) -> Vec<String> {
    subcommand_names()
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// `config` / `shell` 的动词表来自各自的模块，类型也不同。
fn target_verbs(verbs: &[crate::output::help::VerbInfo], partial: &str) -> Vec<String> {
    verbs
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
    if layout.domains().parse(partial).is_none() {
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
    layout: &PathLayout,
) -> Option<Vec<String>> {
    if !matches!(verb, Verb::Clone | Verb::Merge)
        || partial.is_empty()
        || partial.starts_with(['-', '.', '/', '~'])
        || layout.domains().parse(partial).is_some()
    {
        return None;
    }
    if !args.is_empty() {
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

/// `config` / `shell` 的参数：动词表与选项归它们自己，这里只做转接。
fn special_args(
    special: Special,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Vec<String> {
    match special {
        Special::Config => config_args(args, partial, layout),
        Special::Tap => tap_args(args, partial, layout),
        Special::Shell => shell_args(args, partial),
    }
}

/// `remove` / `update` 认账本里的仓库；`add` 的来源在远端，没有候选。
fn tap_args(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        return if partial.starts_with('-') {
            help_flags(partial)
        } else {
            target_verbs(tap::VERBS, partial)
        };
    };
    if !matches!(verb, "list" | "add" | "update" | "remove") {
        return Vec::new();
    }
    if partial.starts_with('-') {
        return help_flags(partial);
    }
    if !args[1..].is_empty() {
        return Vec::new();
    }
    if matches!(verb, "remove" | "update") {
        return tap::installed_repo_keys(layout)
            .into_iter()
            .filter(|key| key.starts_with(partial))
            .collect();
    }
    Vec::new()
}

/// `get` / `set` / `unset` 认设置地址；`set` 的第二位认该地址的候选值。
fn config_args(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        // 刚敲完 `config`：`-` 开头补开关，否则补动词
        return if partial.starts_with('-') {
            help_flags(partial)
        } else {
            target_verbs(config::VERBS, partial)
        };
    };
    if partial.starts_with('-') {
        return config_flags(verb, partial);
    }

    let positional: Vec<&String> = args[1..]
        .iter()
        .filter(|arg| !arg.starts_with('-'))
        .collect();

    match (verb, positional.len()) {
        ("get" | "set" | "unset", 0) => schema::candidates(partial, layout.domains()),
        ("set", 1) => schema::value_candidates(positional[0], partial),
        _ => Vec::new(),
    }
}

/// 本目标自己的开关：`--help` 之外，`set` 认 `--new`、`list` 认 `--json`。
fn config_flags(verb: &str, partial: &str) -> Vec<String> {
    let mut flags = vec!["--help", "-h"];
    match verb {
        "set" => flags.push("--new"),
        "list" => flags.push("--json"),
        _ => {}
    }
    flags
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// `add` / `remove` 的第一位是对象，之后没有候选：目标 shell 由运行环境决定，
/// 补一个 `bash` 出来等于教用户去做一件会被拒绝的事。
fn shell_args(args: &[String], partial: &str) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        return if partial.starts_with('-') {
            help_flags(partial)
        } else {
            target_verbs(shell::VERBS, partial)
        };
    };
    // 拼错的动词不补开关：位置上摆着不会生效的东西，比没有候选更糟
    if !matches!(verb, "add" | "remove") {
        return Vec::new();
    }
    if partial.starts_with('-') {
        return help_flags(partial);
    }
    if !args[1..].is_empty() {
        return Vec::new();
    }

    shell::items()
        .into_iter()
        .filter(|candidate| candidate.starts_with(partial))
        .map(str::to_string)
        .collect()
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
    fn complete_targets_before_the_target() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&[]), "", &layout),
            Some(vec![
                "work@".to_string(),
                "alias@".to_string(),
                "config".to_string(),
                "tap".to_string(),
                "shell".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&[]), "w", &layout),
            Some(vec!["work@".to_string()])
        );
        assert_eq!(
            complete(&words(&[]), "a", &layout),
            Some(vec!["alias@".to_string()])
        );
        // `config` / `tap` / `shell` 只认全名，不补缩写
        assert_eq!(
            complete(&words(&[]), "c", &layout),
            Some(vec!["config".to_string()])
        );
        assert_eq!(
            complete(&words(&[]), "sh", &layout),
            Some(vec!["shell".to_string()])
        );
        assert_eq!(complete(&words(&[]), "nope", &layout), Some(Vec::new()));
    }

    #[test]
    fn complete_file_keys_after_the_domain_token() {
        let (_temp, layout) = fixture();
        fs::write(layout.alias_dir().join("release.byk.json"), "{}").unwrap();

        assert_eq!(
            complete(&words(&[]), "alias@r", &layout),
            Some(vec!["alias@release".to_string()])
        );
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
    fn complete_ignores_dotted_tokens() {
        let (_temp, layout) = fixture();
        // 点号形式是别名路径，不由 `file` 解释
        assert_eq!(complete(&words(&["alias@ops.init"]), "", &layout), None);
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
            opts("clone", "-"),
            Some(vec![
                "--help".to_string(),
                "-h".to_string(),
                "-t".to_string(),
                "--tap".to_string(),
            ])
        );
        assert_eq!(
            opts("clone", "--"),
            Some(vec!["--help".to_string(), "--tap".to_string()])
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

    #[test]
    fn lists_config_verbs_after_the_target() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config"]), "", &layout),
            Some(vec![
                "list".to_string(),
                "get".to_string(),
                "set".to_string(),
                "unset".to_string(),
                "edit".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&["config"]), "s", &layout),
            Some(vec!["set".to_string()])
        );
    }

    #[test]
    fn complete_config_setting_paths() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config", "get"]), "", &layout),
            Some(vec![
                "command.".to_string(),
                "net.".to_string(),
                "tap.".to_string(),
                "domains.".to_string()
            ])
        );
        assert_eq!(
            complete(&words(&["config", "set"]), "net.", &layout),
            Some(vec!["net.github".to_string()])
        );
        // `--new` 在路径之前，不影响后面的候选
        assert_eq!(
            complete(&words(&["config", "set", "--new"]), "", &layout),
            Some(vec![
                "command.".to_string(),
                "net.".to_string(),
                "tap.".to_string(),
                "domains.".to_string()
            ])
        );
    }

    #[test]
    fn complete_config_values_after_a_path() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config", "set", "net.github"]), "", &layout),
            Some(vec!["direct".to_string(), "ghproxy".to_string()])
        );
        // 路径与整数没有候选
        assert_eq!(
            complete(
                &words(&["config", "set", "domains.alias.path"]),
                "",
                &layout
            ),
            Some(Vec::new())
        );
        // 值已给：不再补
        assert_eq!(
            complete(
                &words(&["config", "set", "net.github", "direct"]),
                "",
                &layout
            ),
            Some(Vec::new())
        );
    }

    #[test]
    fn complete_config_flags() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config"]), "-", &layout),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "set"]), "--", &layout),
            Some(vec!["--help".to_string(), "--new".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "list"]), "--", &layout),
            Some(vec!["--help".to_string(), "--json".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "list"]), "", &layout),
            Some(Vec::new())
        );
    }

    #[test]
    fn complete_shell_verbs_and_items() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["shell"]), "", &layout),
            Some(vec!["add".to_string(), "remove".to_string()])
        );
        assert_eq!(
            complete(&words(&["shell", "add"]), "", &layout),
            Some(vec!["completion".to_string()])
        );
        // 对象之后没有候选：目标 shell 由运行环境决定
        assert_eq!(
            complete(&words(&["shell", "add", "completion"]), "b", &layout),
            Some(Vec::new())
        );
        // 动词后的开关照旧，拼错的动词不给
        assert_eq!(
            complete(&words(&["shell", "add"]), "-", &layout),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
        assert_eq!(
            complete(&words(&["shell", "bogus"]), "-", &layout),
            Some(Vec::new())
        );
    }
}
