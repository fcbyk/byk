//! `byk alias.file` 的共享语法：目标解析、verb/option 注册表。
//!
//! 路由层与各动词共用这里，避免互相依赖。

use crate::i18n::{Text, trf};
use crate::resolve::validate_filename;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Invocation {
    pub(crate) stem: String,
    pub(crate) verb: Verb,
    /// 动词后面的参数。
    ///
    /// 帮助请求把目标命令放在这里：`init -h` → `["init"]`。
    pub(crate) args: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UsageError {
    UnknownVerb(String),
    InvalidStem(String),
}

impl UsageError {
    pub(crate) fn render(&self) -> String {
        match self {
            Self::UnknownVerb(verb) => trf!(
                "{}\nHint: to run an alias from this file, use `byk alias.run <file> <key>`",
                "{}\n提示：要运行这个文件里的别名，请用 `byk alias.run <文件> <键>`",
                unknown_verb_message(verb)
            ),
            Self::InvalidStem(stem) => invalid_stem_message(stem),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    Init,
    Destroy,
    Clear,
    Set,
    Remove,
    Json,
    Path,
    Rename,
    Clone,
    Merge,
    Link,
    Help,
}

pub(crate) struct VerbInfo {
    pub(crate) name: &'static str,
    pub(crate) verb: Verb,
    pub(crate) description: Text,
    /// 位置参数片段；`[options]` 由是否有选项自动追加。
    pub(crate) usage: Text,
}

/// 已注册的动词；顺序即错误提示、补全与帮助输出顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "init",
        verb: Verb::Init,
        description: Text {
            en: "Create this alias file",
            zh: "创建这个别名文件",
        },
        usage: Text::new("", ""),
    },
    VerbInfo {
        name: "destroy",
        verb: Verb::Destroy,
        description: Text {
            en: "Delete this alias file",
            zh: "删除这个别名文件",
        },
        usage: Text::new("", ""),
    },
    VerbInfo {
        name: "clear",
        verb: Verb::Clear,
        description: Text {
            en: "Reset this alias file to an empty object",
            zh: "把这个别名文件重置为空对象",
        },
        usage: Text::new("", ""),
    },
    VerbInfo {
        name: "set",
        verb: Verb::Set,
        description: Text {
            en: "Create or update an alias",
            zh: "创建或更新别名",
        },
        usage: Text::new("[key]", "[键]"),
    },
    VerbInfo {
        name: "remove",
        verb: Verb::Remove,
        description: Text {
            en: "Remove an alias or group",
            zh: "删除别名或分组",
        },
        usage: Text::new("<key>", "<键>"),
    },
    VerbInfo {
        name: "json",
        verb: Verb::Json,
        description: Text {
            en: "Show this alias file's JSON",
            zh: "显示这个别名文件的 JSON",
        },
        usage: Text::new("", ""),
    },
    VerbInfo {
        name: "path",
        verb: Verb::Path,
        description: Text {
            en: "Print this alias file's absolute path",
            zh: "打印这个别名文件的绝对路径",
        },
        usage: Text::new("", ""),
    },
    VerbInfo {
        name: "rename",
        verb: Verb::Rename,
        description: Text {
            en: "Rename this alias file",
            zh: "重命名这个别名文件",
        },
        usage: Text::new("<new-name>", "<新名称>"),
    },
    VerbInfo {
        name: "clone",
        verb: Verb::Clone,
        description: Text {
            en: "Copy a local or remote alias file into this file",
            zh: "把本地或远程别名文件复制到这个文件",
        },
        usage: Text::new("<source>", "<来源>"),
    },
    VerbInfo {
        name: "merge",
        verb: Verb::Merge,
        description: Text {
            en: "Merge another alias file's top-level aliases into this file",
            zh: "把另一个别名文件的顶层别名合并到这个文件",
        },
        usage: Text::new("<source>", "<来源>"),
    },
    VerbInfo {
        name: "link",
        verb: Verb::Link,
        description: Text {
            en: "Point this file at another alias file",
            zh: "让这个文件指向另一个别名文件",
        },
        usage: Text::new("<target>", "<目标>"),
    },
];

/// 每个命令都有的帮助开关；`-h` / `--help` 不是命令，而是选项。
pub(crate) const HELP_FLAGS: [&str; 2] = ["--help", "-h"];

pub(crate) fn is_help_flag(arg: &str) -> bool {
    HELP_FLAGS.contains(&arg)
}

pub(crate) struct OptionInfo {
    pub(crate) verb: Verb,
    pub(crate) syntax: &'static str,
    pub(crate) description: Text,
}

/// 每个动词自己的选项；顺序即帮助输出顺序。
pub(crate) const OPTIONS: &[OptionInfo] = &[
    OptionInfo {
        verb: Verb::Init,
        syntax: "--link",
        description: Text {
            en: "Create as a link to another alias file",
            zh: "创建为指向另一个别名文件的链接",
        },
    },
    OptionInfo {
        verb: Verb::Destroy,
        syntax: "--yes",
        description: Text {
            en: "Skip confirmation",
            zh: "跳过确认",
        },
    },
    OptionInfo {
        verb: Verb::Clear,
        syntax: "--yes",
        description: Text {
            en: "Skip confirmation",
            zh: "跳过确认",
        },
    },
    OptionInfo {
        verb: Verb::Json,
        syntax: "--expand",
        description: Text {
            en: "Expand file variables and pretty-print",
            zh: "展开文件变量并美化输出",
        },
    },
    OptionInfo {
        verb: Verb::Json,
        syntax: "--no-check",
        description: Text {
            en: "Skip JSON validation and print raw",
            zh: "跳过 JSON 校验，按原样打印",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--cmd <command>",
        description: Text {
            en: "Set the alias command",
            zh: "设置别名命令",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--cwd <path>",
        description: Text {
            en: "Set the working directory",
            zh: "设置工作目录",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--mode <mode>",
        description: Text {
            en: "Set the execution mode",
            zh: "设置执行模式",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--desc <text>",
        description: Text {
            en: "Set the description",
            zh: "设置描述",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--recursive",
        description: Text {
            en: "Allow re-entry on the call chain",
            zh: "允许在调用链上重入",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--no-recursive",
        description: Text {
            en: "Remove the recursive flag",
            zh: "移除 recursive 标记",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--private",
        description: Text {
            en: "Keep this file or alias out of merged lookup",
            zh: "让这个文件或别名不参与合并查找",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--no-private",
        description: Text {
            en: "Expose it to merged lookup again",
            zh: "重新让它参与合并查找",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--unset <fields>",
        description: Text {
            en: "Remove metadata fields",
            zh: "移除元数据字段",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        syntax: "--paths <dir>",
        description: Text {
            en: "Prepend directories to PATH (omit key)",
            zh: "把目录前置到 PATH（省略 key）",
        },
    },
];

impl Verb {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        VERBS
            .iter()
            .find(|info| info.name == raw)
            .map(|info| info.verb)
    }
}

pub(crate) fn invalid_stem_message(stem: &str) -> String {
    trf!(
        "Invalid file name: {:?}\nHint: file name may contain only ASCII letters, digits, `-`, `_`, or CJK ideographs",
        "文件名无效：{:?}\n提示：文件名只能包含 ASCII 字母、数字、`-`、`_` 或中日韩表意文字",
        stem
    )
}

fn verb_names() -> Vec<&'static str> {
    VERBS.iter().map(|info| info.name).collect()
}

pub(crate) fn unknown_verb_message(verb: &str) -> String {
    trf!(
        "Unknown command: {:?}\nAvailable: {}",
        "未知命令：{:?}\n可用命令：{}",
        verb,
        verb_names().join(", ")
    )
}

/// 解析 `byk alias.file <target> [command] [args...]` 的目标与动词。
///
/// 目标是别名基础目录里的文件名主干；`.` 表示匿名文件 `.byk.json`。
pub(crate) fn parse(token: &str, args: &[String]) -> Result<Invocation, UsageError> {
    let stem = match token {
        "." => "",
        other => {
            if other.is_empty() || other.starts_with('-') || !validate_filename(other) {
                return Err(UsageError::InvalidStem(other.to_string()));
            }
            other
        }
    };

    let build = |verb: Verb, args: Vec<String>| Invocation {
        stem: stem.to_string(),
        verb,
        args,
    };

    let Some(name) = args.first().map(String::as_str) else {
        return Ok(build(Verb::Help, Vec::new()));
    };
    if is_help_flag(name) {
        return Ok(build(Verb::Help, Vec::new()));
    }

    let Some(verb) = Verb::parse(name) else {
        return Err(UsageError::UnknownVerb(name.to_string()));
    };
    let rest = &args[1..];
    if rest.iter().any(|arg| is_help_flag(arg)) {
        return Ok(build(Verb::Help, vec![name.to_string()]));
    }

    Ok(build(verb, rest.to_vec()))
}

/// 动词的说明；帮助与测试按名字查同一份注册表。
pub(crate) fn describe_verb(name: &str) -> Option<&'static str> {
    VERBS
        .iter()
        .find(|info| info.name == name)
        .map(|info| info.description.get())
}

/// 选项的开关名（`syntax` 的第一个词，去掉 `<value>` 占位）。
pub(crate) fn option_flag(info: &OptionInfo) -> &'static str {
    info.syntax.split_whitespace().next().unwrap_or(info.syntax)
}

/// 选项的说明；按开关名查。
pub(crate) fn describe_option(flag: &str) -> Option<&'static str> {
    OPTIONS
        .iter()
        .find(|info| option_flag(info) == flag)
        .map(|info| info.description.get())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn parses_a_named_target() {
        assert_eq!(
            parse_ok("ops", &["init"]),
            Invocation {
                stem: "ops".into(),
                verb: Verb::Init,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn dot_is_the_anonymous_target() {
        assert_eq!(parse_ok(".", &["init"]).stem, "");
        assert_eq!(
            parse_ok(".", &[]),
            Invocation {
                stem: String::new(),
                verb: Verb::Help,
                args: Vec::new(),
            }
        );
    }

    #[test]
    fn bare_file_shows_help() {
        assert_eq!(
            parse_ok("ops", &[]),
            Invocation {
                stem: "ops".into(),
                verb: Verb::Help,
                args: Vec::new(),
            }
        );
        assert_eq!(parse_ok("ops", &["--help"]).verb, Verb::Help);
        assert_eq!(parse_ok("ops", &["--help"]).args, Vec::<String>::new());
        assert_eq!(parse_ok("ops", &["-h"]).verb, Verb::Help);
    }

    #[test]
    fn parse_verb_help_flag_targets_the_verb() {
        assert_eq!(
            parse_ok("ops", &["init", "-h"]),
            Invocation {
                stem: "ops".into(),
                verb: Verb::Help,
                args: vec!["init".into()],
            }
        );
        assert_eq!(
            parse_ok("ops", &["set", "build", "--help"]).args,
            vec!["set".to_string()]
        );
    }

    #[test]
    fn help_is_not_a_verb() {
        assert_eq!(
            parse_err("ops", &["help"]),
            UsageError::UnknownVerb("help".into())
        );
    }

    #[test]
    fn invalid_targets_are_rejected_as_file_names() {
        for token in [
            "hello.sdf",
            "ops.init",
            "alias@ops",
            "work@ops",
            "a/b",
            "a b",
            "",
            "--bogus",
        ] {
            assert_eq!(
                parse_err(token, &[]),
                UsageError::InvalidStem(token.to_string()),
                "{token}"
            );
        }
    }

    #[test]
    fn parse_unknown_verb() {
        assert_eq!(
            parse_err("ops", &["explode"]),
            UsageError::UnknownVerb("explode".into())
        );
        assert_eq!(
            parse_err("ops", &["explode"]).render(),
            "Unknown command: \"explode\"\nAvailable: init, destroy, clear, set, remove, json, path, rename, clone, merge, link\nHint: to run an alias from this file, use `byk alias.run <file> <key>`"
        );
    }

    #[test]
    fn invalid_stem_renders_the_file_name_hint() {
        let error = parse_err("hello.sdf", &[]);
        assert_eq!(error, UsageError::InvalidStem("hello.sdf".into()));
        assert!(
            error
                .render()
                .starts_with("Invalid file name: \"hello.sdf\"")
        );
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
            parse_ok("ops", &["destroy"]),
            Invocation {
                stem: "ops".into(),
                verb: Verb::Destroy,
                args: Vec::new(),
            }
        );
    }
}
