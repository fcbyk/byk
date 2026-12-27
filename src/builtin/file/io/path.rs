//! 文件地址的解析与目标文件定位。

use std::fs;
use std::path::{Path, PathBuf};

use crate::i18n::trf;
use crate::model::{PathLayout, Scope};

/// 目标文件名：`<stem>.byk.json`，空 stem 为 `.byk.json`。
pub(crate) fn target_path(base: &Path, stem: &str) -> PathBuf {
    if stem.is_empty() {
        base.join(".byk.json")
    } else {
        base.join(format!("{}.byk.json", stem))
    }
}

/// 按域解析目标路径；`work` 取当前目录，命名域查注册表。
pub(crate) fn resolve_target(
    scope: &Scope,
    stem: &str,
    layout: &PathLayout,
) -> Result<PathBuf, String> {
    let root = layout
        .root_of(scope)
        .ok_or_else(|| trf!("Unknown domain: {}", "未知域：{}", scope.name()))?;
    Ok(target_path(&root, stem))
}

/// 目标不存在时的错误；别的域有同名文件时给出切换提示。
pub(crate) fn not_found_message(
    scope: &Scope,
    stem: &str,
    target: &Path,
    layout: &PathLayout,
    verb: &str,
) -> String {
    let mut message = trf!("File not found: {}", "文件不存在：{}", target.display());

    for other in std::iter::once(Scope::Work).chain(
        layout
            .domains()
            .names()
            .map(|name| Scope::Named(name.to_string())),
    ) {
        if &other == scope {
            continue;
        }
        let Ok(other_path) = resolve_target(&other, stem, layout) else {
            continue;
        };
        if other_path == target || fs::symlink_metadata(&other_path).is_err() {
            continue;
        }
        message.push_str(&trf!(
            "\nHint: another {} file exists at {}; use `byk alias.file {}{} {}`",
            "\n提示：另一个 {} 文件存在于 {}；请用 `byk alias.file {}{} {}`",
            other.name(),
            other_path.display(),
            other.token(),
            stem,
            verb
        ));
        break;
    }

    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::file::spec::{
        Invocation, UsageError, Verb, describe_verb, parse, split_head,
    };

    fn layout() -> PathLayout {
        PathLayout::from_dirs(PathBuf::from("/base"), PathBuf::from("/base/alias"))
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn parse_ok(token: &str, values: &[&str]) -> Invocation {
        parse(&layout(), token, &args(values)).expect("expected a command")
    }

    fn parse_err(token: &str, values: &[&str]) -> UsageError {
        parse(&layout(), token, &args(values)).expect_err("expected an error")
    }

    #[test]
    fn parse_alias_init() {
        assert_eq!(
            parse_ok("alias@ops", &["init"]),
            Invocation {
                scope: Scope::Named("alias".into()),
                stem: "ops".into(),
                verb: Verb::Init,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn parse_local_init() {
        assert_eq!(
            parse_ok("work@ops", &["init"]),
            Invocation {
                scope: Scope::Work,
                stem: "ops".into(),
                verb: Verb::Init,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn parse_anonymous_files() {
        assert_eq!(parse_ok("alias@", &["init"]).stem, "");
        assert_eq!(parse_ok("work@", &["init"]).scope, Scope::Work);
    }

    #[test]
    fn parse_bare_file_shows_help() {
        assert_eq!(
            parse_ok("alias@ops", &[]),
            Invocation {
                scope: Scope::Named("alias".into()),
                stem: "ops".into(),
                verb: Verb::Help,
                args: Vec::new(),
            }
        );
        assert_eq!(parse_ok("alias@ops", &["--help"]).verb, Verb::Help);
        assert_eq!(
            parse_ok("alias@ops", &["--help"]).args,
            Vec::<String>::new()
        );
        assert_eq!(parse_ok("alias@ops", &["-h"]).verb, Verb::Help);
    }

    #[test]
    fn parse_verb_help_flag_targets_the_verb() {
        assert_eq!(
            parse_ok("alias@ops", &["init", "-h"]),
            Invocation {
                scope: Scope::Named("alias".into()),
                stem: "ops".into(),
                verb: Verb::Help,
                args: vec!["init".into()],
            }
        );
        assert_eq!(
            parse_ok("alias@ops", &["set", "build", "--help"]).args,
            vec!["set".to_string()]
        );
    }

    #[test]
    fn help_is_not_a_verb() {
        assert_eq!(
            parse_err("alias@ops", &["help"]),
            UsageError::UnknownVerb("help".into())
        );
    }

    #[test]
    fn dotted_tokens_are_aliases_not_files() {
        for token in [
            "alias@ops.init",
            "work@ops.init.prod",
            "ops.init",
            "alias@ops.",
        ] {
            assert_eq!(
                parse(&layout(), token, &[]),
                Err(UsageError::UnknownTarget(token.to_string())),
                "{token}"
            );
        }
    }

    #[test]
    fn parse_unknown_verb() {
        assert_eq!(
            parse_err("alias@ops", &["explode"]),
            UsageError::UnknownVerb("explode".into())
        );
    }

    #[test]
    fn parse_invalid_stem() {
        assert_eq!(
            parse_err("alias@a/b", &["init"]),
            UsageError::InvalidStem("a/b".into())
        );
        assert_eq!(
            parse_err("alias@a b", &["init"]),
            UsageError::InvalidStem("a b".into())
        );
    }

    #[test]
    fn a_bare_word_is_not_a_file() {
        // 文件地址必须带 `@`：内置命令（`config` / `completion` 等）由 `-c` 接走，裸词到这里就是错
        assert_eq!(
            parse(&layout(), "file", &args(&["list"])),
            Err(UsageError::UnknownTarget("file".to_string()))
        );
    }

    #[test]
    fn double_at_keeps_its_scope() {
        // 三级前缀不能把 `alias@file` 的 Global 语义带歪
        assert_eq!(
            parse_ok("alias@config", &["init"]).scope,
            Scope::Named("alias".into())
        );
    }

    #[test]
    fn only_scoped_tokens_are_file_addresses() {
        assert!(split_head(&layout(), "alias@config").is_some());
        assert!(split_head(&layout(), "config").is_none());
    }

    #[test]
    fn describe_file_verbs() {
        assert_eq!(describe_verb("init"), Some("Create this alias file"));
        assert_eq!(describe_verb("destroy"), Some("Delete this alias file"));
        assert_eq!(
            describe_verb("clear"),
            Some("Reset this alias file to an empty object")
        );
        assert_eq!(describe_verb("set"), Some("Create or update an alias"));
        assert_eq!(describe_verb("remove"), Some("Remove an alias or group"));
        assert_eq!(describe_verb("json"), Some("Show this alias file's JSON"));
        assert_eq!(
            describe_verb("path"),
            Some("Print this alias file's absolute path")
        );
        assert_eq!(describe_verb("rename"), Some("Rename this alias file"));
        assert_eq!(
            describe_verb("clone"),
            Some("Copy a local or remote alias file into this file")
        );
        assert_eq!(
            describe_verb("link"),
            Some("Point this file at another alias file")
        );
        assert_eq!(describe_verb("help"), None);
        assert_eq!(describe_verb("ops.init"), None);
    }

    #[test]
    fn parse_alias_destroy() {
        assert_eq!(
            parse_ok("alias@ops", &["destroy"]),
            Invocation {
                scope: Scope::Named("alias".into()),
                stem: "ops".into(),
                verb: Verb::Destroy,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn target_path_named_and_anonymous() {
        assert_eq!(
            target_path(Path::new("/base"), "ops"),
            PathBuf::from("/base/ops.byk.json")
        );
        assert_eq!(
            target_path(Path::new("/base"), ""),
            PathBuf::from("/base/.byk.json")
        );
    }
}
