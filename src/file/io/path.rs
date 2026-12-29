//! 文件地址的解析与目标文件定位。
//!
//! 域只在 [`Target::resolve`] 里翻译成来源目录；动词与 IO 只按 `Target` 的路径工作。

use std::fs;
use std::path::{Path, PathBuf};

use crate::i18n::trf;
use crate::model::{AliasSource, PathLayout, Scope, build_file_label};

/// 目标文件名：`<stem>.byk.json`，空 stem 为 `.byk.json`。
pub(crate) fn target_path(base: &Path, stem: &str) -> PathBuf {
    if stem.is_empty() {
        base.join(".byk.json")
    } else {
        base.join(format!("{}.byk.json", stem))
    }
}

/// 一次文件命令的目标：域已翻译成来源目录，`path` 是唯一定位信息，标签仅用于展示。
#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) source: AliasSource,
    pub(crate) stem: String,
    pub(crate) path: PathBuf,
}

impl Target {
    /// 语法层解析出的 `(域, 文件名)` → 目标；域 → 目录的翻译只发生在这一处。
    pub(crate) fn resolve(layout: &PathLayout, scope: &Scope, stem: &str) -> Result<Self, String> {
        let source = layout
            .source_of(scope)
            .ok_or_else(|| trf!("Unknown domain: {}", "未知域：{}", scope.name()))?;
        Ok(Self::at(source, stem))
    }

    fn at(source: AliasSource, stem: &str) -> Self {
        let path = target_path(&source.dir, stem);
        Self {
            source,
            stem: stem.to_string(),
            path,
        }
    }

    /// 同一目录下的另一个文件名（`rename` 用）。
    pub(crate) fn with_stem(&self, stem: &str) -> Self {
        Self::at(self.source.clone(), stem)
    }

    /// 展示与提示用的完整文件标签：`alias@ops`。
    pub(crate) fn label(&self) -> String {
        build_file_label(&self.stem, self.source.label)
    }

    /// 地址前缀：`alias@`。
    pub(crate) fn prefix(&self) -> String {
        format!("{}@", self.source.label)
    }

    /// 测试用：从语法层的域 + 文件名构造目标。
    #[cfg(test)]
    pub(crate) fn for_scope(layout: &PathLayout, scope: Scope, stem: &str) -> Self {
        Self::resolve(layout, &scope, stem).expect("test target should resolve")
    }
}

/// 目标不存在时的错误；别的来源有同名文件时给出切换提示。
pub(crate) fn not_found_message(target: &Target, layout: &PathLayout, verb: &str) -> String {
    let mut message = trf!(
        "File not found: {}",
        "文件不存在：{}",
        target.path.display()
    );
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    for other in layout.sources(&cwd) {
        if other.label == target.source.label {
            continue;
        }
        let other_path = target_path(&other.dir, &target.stem);
        if other_path == target.path || fs::symlink_metadata(&other_path).is_err() {
            continue;
        }
        message.push_str(&trf!(
            "\nHint: another {} file exists at {}; use `byk alias.file {}@{} {}`",
            "\n提示：另一个 {} 文件存在于 {}；请用 `byk alias.file {}@{} {}`",
            other.label,
            other_path.display(),
            other.label,
            target.stem,
            verb
        ));
        break;
    }

    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::spec::{Invocation, UsageError, Verb, describe_verb, parse, split_head};

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn parse_ok(token: &str, values: &[&str]) -> Invocation {
        parse(token, &args(values)).expect("expected a command")
    }

    fn parse_err(token: &str, values: &[&str]) -> UsageError {
        parse(token, &args(values)).expect_err("expected an error")
    }

    #[test]
    fn parse_alias_init() {
        assert_eq!(
            parse_ok("alias@ops", &["init"]),
            Invocation {
                scope: Scope::Alias,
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
                scope: Scope::Alias,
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
                scope: Scope::Alias,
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
                parse(token, &[]),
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
            parse("file", &args(&["list"])),
            Err(UsageError::UnknownTarget("file".to_string()))
        );
    }

    #[test]
    fn double_at_keeps_its_scope() {
        // 三级前缀不能把 `alias@file` 的 Global 语义带歪
        assert_eq!(parse_ok("alias@config", &["init"]).scope, Scope::Alias);
    }

    #[test]
    fn only_scoped_tokens_are_file_addresses() {
        assert!(split_head("alias@config").is_some());
        assert!(split_head("config").is_none());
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
                scope: Scope::Alias,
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
