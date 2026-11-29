//! 文件命令 token 的解析与目标文件定位。

use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{PathLayout, Scope};
use crate::resolve::validate_filename;

use crate::filecmd::spec::invalid_stem_message;

/// `__api__ file` 的返回内容：key 对应的域与目标文件路径。
pub(crate) struct FileAddress {
    pub scope: Scope,
    pub path: PathBuf,
}

/// 文件命令的目标文件名：`<stem>.byk.json`，空 stem 为 `.byk.json`。
pub(crate) fn target_path(base: &Path, stem: &str) -> PathBuf {
    if stem.is_empty() {
        base.join(".byk.json")
    } else {
        base.join(format!("{}.byk.json", stem))
    }
}

/// 按域解析文件命令的目标路径；`work` 取当前目录，命名域查注册表。
pub(crate) fn resolve_target(
    scope: &Scope,
    stem: &str,
    layout: &PathLayout,
) -> Result<PathBuf, String> {
    let root = layout
        .root_of(scope)
        .ok_or_else(|| format!("Unknown domain: {}", scope.name()))?;
    Ok(target_path(&root, stem))
}

/// 解析文件 key（`work@name` / `global@name` / `work@` / `global@`）为目标地址。
///
/// 与 `path` 共用文件名校验和域选择；不读取文件，也不要求文件存在。
pub(crate) fn address_for_key(key: &str, layout: &PathLayout) -> Result<FileAddress, String> {
    let Some((scope, stem)) = layout.domains().parse(key) else {
        return Err(format!(
            "Invalid file key: {:?}\nHint: expected {}",
            key,
            key_forms(layout)
        ));
    };
    if scope == Scope::Special {
        return Err(format!(
            "Special files are not alias files: {}\nHint: alias file keys are {}",
            key,
            stem_forms(layout)
        ));
    }
    if !validate_filename(stem) {
        return Err(invalid_stem_message(stem));
    }
    let path = resolve_target(&scope, stem, layout)?;
    Ok(FileAddress { scope, path })
}

/// 带 `<name>` 的 key 写法；顺序与域名列表一致。
fn stem_forms(layout: &PathLayout) -> String {
    let mut forms = vec!["work@<name>".to_string()];
    forms.extend(
        layout
            .domains()
            .names()
            .map(|name| format!("{}@<name>", name)),
    );
    forms.join(" or ")
}

fn key_forms(layout: &PathLayout) -> String {
    let mut forms = vec![stem_forms(layout)];
    let mut anonymous = vec!["work@".to_string()];
    anonymous.extend(layout.domains().names().map(|name| format!("{}@", name)));
    forms.push(anonymous.join(" or "));
    forms.join(", ")
}

/// 目标不存在时的错误；别的域有同名文件时给出切换提示。
pub(crate) fn not_found_message(
    scope: &Scope,
    stem: &str,
    target: &Path,
    layout: &PathLayout,
    verb: &str,
) -> String {
    let mut message = format!("File not found: {}", target.display());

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
        message.push_str(&format!(
            "\nHint: a {} file exists at {}; use {}{} {}",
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
    use crate::filecmd::spec::{
        FileCommand, FileCommandError, ParseResult, Verb, claims, describe_verb, is_file_head,
        parse,
    };

    fn layout() -> PathLayout {
        PathLayout::from_dirs(PathBuf::from("/base"), PathBuf::from("/base/alias"))
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn parse_ok(head: &str, values: &[&str]) -> FileCommand {
        match parse(&layout(), head, &args(values)) {
            ParseResult::Command(command) => command,
            other => panic!("expected command, got {:?}", other),
        }
    }

    fn parse_err(head: &str, values: &[&str]) -> FileCommandError {
        match parse(&layout(), head, &args(values)) {
            ParseResult::Error(err) => err,
            other => panic!("expected error, got {:?}", other),
        }
    }

    #[test]
    fn parse_global_init() {
        assert_eq!(
            parse_ok("global@ops", &["init"]),
            FileCommand {
                scope: Scope::Named("global".into()),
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
            FileCommand {
                scope: Scope::Work,
                stem: "ops".into(),
                verb: Verb::Init,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn parse_anonymous_files() {
        assert_eq!(parse_ok("global@", &["init"]).stem, "");
        assert_eq!(parse_ok("work@", &["init"]).scope, Scope::Work);
    }

    #[test]
    fn parse_bare_file_shows_help() {
        assert_eq!(
            parse_ok("global@ops", &[]),
            FileCommand {
                scope: Scope::Named("global".into()),
                stem: "ops".into(),
                verb: Verb::Help,
                args: Vec::new(),
            }
        );
        assert_eq!(parse_ok("global@ops", &["--help"]).verb, Verb::Help);
        assert_eq!(
            parse_ok("global@ops", &["--help"]).args,
            Vec::<String>::new()
        );
        assert_eq!(parse_ok("global@ops", &["-h"]).verb, Verb::Help);
    }

    #[test]
    fn parse_verb_help_flag_targets_the_verb() {
        assert_eq!(
            parse_ok("global@ops", &["init", "-h"]),
            FileCommand {
                scope: Scope::Named("global".into()),
                stem: "ops".into(),
                verb: Verb::Help,
                args: vec!["init".into()],
            }
        );
        assert_eq!(
            parse_ok("global@ops", &["set", "build", "--help"]).args,
            vec!["set".to_string()]
        );
    }

    #[test]
    fn help_is_not_a_verb() {
        assert_eq!(
            parse_err("global@ops", &["help"]),
            FileCommandError::UnknownVerb("help".into())
        );
    }

    #[test]
    fn parse_exact_alias_is_not_a_file_command() {
        assert_eq!(
            parse(&layout(), "global@ops.init", &[]),
            ParseResult::NotFileCommand
        );
        assert_eq!(
            parse(&layout(), "work@ops.init.prod", &[]),
            ParseResult::NotFileCommand
        );
        assert_eq!(
            parse(&layout(), "ops.init", &[]),
            ParseResult::NotFileCommand
        );
        assert_eq!(
            parse(&layout(), "global@ops.", &[]),
            ParseResult::NotFileCommand
        );
    }

    #[test]
    fn parse_unknown_verb() {
        assert_eq!(
            parse_err("global@ops", &["explode"]),
            FileCommandError::UnknownVerb("explode".into())
        );
    }

    #[test]
    fn parse_invalid_stem() {
        assert_eq!(
            parse_err("global@a/b", &["init"]),
            FileCommandError::InvalidStem("a/b".into())
        );
        assert_eq!(
            parse_err("global@a b", &["init"]),
            FileCommandError::InvalidStem("a b".into())
        );
    }

    #[test]
    fn parse_system_file_keeps_args_verbatim() {
        assert_eq!(
            parse(&layout(), "special@config", &args(&["banner", "never"])),
            ParseResult::System {
                stem: "config".into(),
                args: args(&["banner", "never"]),
            }
        );
        // 特殊文件没有动词表，`-h` 也原样交给目标文件
        assert_eq!(
            parse(&layout(), "special@config", &args(&["-h"])),
            ParseResult::System {
                stem: "config".into(),
                args: args(&["-h"]),
            }
        );
    }

    #[test]
    fn system_file_skips_the_dot_rule() {
        // 点号规则只属于别名：`special@config.set` 必须留在特殊文件命名空间里，
        // 否则会掉进别名查找，报一句 "alias not found"。
        assert_eq!(
            parse(&layout(), "special@config.set", &[]),
            ParseResult::System {
                stem: "config.set".into(),
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn system_file_keeps_an_empty_stem() {
        // 空名字归 special 报错，解析层既不 panic 也不吞掉
        assert_eq!(
            parse(&layout(), "special@", &[]),
            ParseResult::System {
                stem: String::new(),
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn double_at_keeps_its_scope() {
        // 三级前缀不能把 `global@file` 的 Global 语义带歪
        assert_eq!(
            parse_ok("global@config", &["init"]).scope,
            Scope::Named("global".into())
        );
    }

    #[test]
    fn system_files_are_claimed_but_not_alias_file_heads() {
        assert!(claims(&layout(), "special@config", &args(&["banner"])));
        assert!(!is_file_head(&layout(), "special@config"));
        assert!(is_file_head(&layout(), "global@config"));
    }

    #[test]
    fn claims_file_command_namespace() {
        assert!(claims(&layout(), "global@ops", &args(&["init"])));
        assert!(claims(&layout(), "global@ops", &args(&["explode"])));
        assert!(claims(&layout(), "global@ops", &[]));
        assert!(!claims(&layout(), "global@ops.init", &[]));
        assert!(!claims(&layout(), "normal", &args(&["init"])));
    }

    #[test]
    fn describe_file_command_verbs() {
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
    fn parse_global_destroy() {
        assert_eq!(
            parse_ok("global@ops", &["destroy"]),
            FileCommand {
                scope: Scope::Named("global".into()),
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
