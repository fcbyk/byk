//! 文件对象方法的共享语法：verb/option 注册表与方法切分。
//!
//! 路由层与各动词共用这里，避免互相依赖。

use crate::i18n::{Text, trf};
use crate::model::Scope;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Invocation {
    pub(crate) scope: Scope,
    pub(crate) stem: String,
    pub(crate) verb: Verb,
    /// 动词后面的参数。
    ///
    /// 帮助请求把目标命令放在这里：`init -h` → `["init"]`。
    pub(crate) args: Vec<String>,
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
    VerbInfo {
        name: "help",
        verb: Verb::Help,
        description: Text {
            en: "Show help for this alias file or a command",
            zh: "显示这个别名文件或命令的帮助",
        },
        usage: Text::new("[command]", "[命令]"),
    },
];

/// 每个命令都有的帮助开关；`-h` / `--help` 不是命令，而是选项。
pub(crate) const HELP_FLAGS: [&str; 2] = ["--help", "-h"];

pub(crate) fn is_help_flag(arg: &str) -> bool {
    HELP_FLAGS.contains(&arg)
}

pub(crate) struct OptionInfo {
    pub(crate) verb: Verb,
    pub(crate) flag: &'static str,
    pub(crate) syntax: &'static str,
    pub(crate) description: Text,
}

/// 每个动词自己的选项；顺序即补全与帮助输出顺序。
pub(crate) const OPTIONS: &[OptionInfo] = &[
    OptionInfo {
        verb: Verb::Init,
        flag: "--link",
        syntax: "--link",
        description: Text {
            en: "Create as a link to another alias file",
            zh: "创建为指向另一个别名文件的链接",
        },
    },
    OptionInfo {
        verb: Verb::Destroy,
        flag: "--yes",
        syntax: "--yes",
        description: Text {
            en: "Skip confirmation",
            zh: "跳过确认",
        },
    },
    OptionInfo {
        verb: Verb::Clear,
        flag: "--yes",
        syntax: "--yes",
        description: Text {
            en: "Skip confirmation",
            zh: "跳过确认",
        },
    },
    OptionInfo {
        verb: Verb::Json,
        flag: "--expand",
        syntax: "--expand",
        description: Text {
            en: "Expand file variables and pretty-print",
            zh: "展开文件变量并美化输出",
        },
    },
    OptionInfo {
        verb: Verb::Json,
        flag: "--no-check",
        syntax: "--no-check",
        description: Text {
            en: "Skip JSON validation and print raw",
            zh: "跳过 JSON 校验，按原样打印",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--cmd",
        syntax: "--cmd <command>",
        description: Text {
            en: "Set the alias command",
            zh: "设置别名命令",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--cwd",
        syntax: "--cwd <path>",
        description: Text {
            en: "Set the working directory",
            zh: "设置工作目录",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--mode",
        syntax: "--mode <mode>",
        description: Text {
            en: "Set the execution mode",
            zh: "设置执行模式",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--desc",
        syntax: "--desc <text>",
        description: Text {
            en: "Set the description",
            zh: "设置描述",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--recursive",
        syntax: "--recursive",
        description: Text {
            en: "Allow re-entry on the call chain",
            zh: "允许在调用链上重入",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--no-recursive",
        syntax: "--no-recursive",
        description: Text {
            en: "Remove the recursive flag",
            zh: "移除 recursive 标记",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--private",
        syntax: "--private",
        description: Text {
            en: "Keep this file or alias out of merged lookup",
            zh: "让这个文件或别名不参与合并查找",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--no-private",
        syntax: "--no-private",
        description: Text {
            en: "Expose it to merged lookup again",
            zh: "重新让它参与合并查找",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--unset",
        syntax: "--unset <fields>",
        description: Text {
            en: "Remove metadata fields",
            zh: "移除元数据字段",
        },
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--paths",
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

/// 首词里的文件地址与方法：`alias@ops.init` → (`alias@ops`, Some(`init`))。
///
/// 文件名与域名都不能含 `.`，所以 `@` 后第一个 `.` 就是方法分隔符；不含 `@` 的
/// 词不是文件地址，原样返回且没有方法。`alias@ops.` 给出空方法。
pub(crate) fn split_method(token: &str) -> (&str, Option<&str>) {
    let Some(at) = token.find('@') else {
        return (token, None);
    };
    let rest = &token[at + 1..];
    match rest.find('.') {
        Some(dot) => {
            let cut = at + 1 + dot;
            (&token[..cut], Some(&token[cut + 1..]))
        }
        None => (token, None),
    }
}

pub(crate) fn describe_verb(name: &str) -> Option<&'static str> {
    VERBS
        .iter()
        .find(|info| info.name == name)
        .map(|info| info.description.get())
}

pub(crate) fn describe_option(flag: &str) -> Option<&'static str> {
    OPTIONS
        .iter()
        .find(|info| info.flag == flag)
        .map(|info| info.description.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_method_cuts_at_the_first_dot_after_at() {
        assert_eq!(split_method("alias@ops.init"), ("alias@ops", Some("init")));
        assert_eq!(split_method("work@ops.set"), ("work@ops", Some("set")));
        assert_eq!(split_method("w@ops.json"), ("w@ops", Some("json")));
        // 匿名文件：`work@.init`
        assert_eq!(split_method("work@.init"), ("work@", Some("init")));
        // 尾点给出空方法
        assert_eq!(split_method("alias@ops."), ("alias@ops", Some("")));
        // 多点：方法里带着多余的点，由调用方当未知方法报错
        assert_eq!(
            split_method("alias@ops.set.x"),
            ("alias@ops", Some("set.x"))
        );
        // 方法名里的点与 `@` 之后无点都归地址
        assert_eq!(split_method("alias@ops"), ("alias@ops", None));
        // 不含 `@` 的词不是文件地址
        assert_eq!(split_method("ops.init"), ("ops.init", None));
        assert_eq!(split_method("file"), ("file", None));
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
            describe_verb("merge"),
            Some("Merge another alias file's top-level aliases into this file")
        );
        assert_eq!(
            describe_verb("link"),
            Some("Point this file at another alias file")
        );
        assert_eq!(
            describe_verb("help"),
            Some("Show help for this alias file or a command")
        );
        assert_eq!(describe_verb("nope"), None);
    }

    #[test]
    fn describe_file_options() {
        assert_eq!(describe_option("--cmd"), Some("Set the alias command"));
        assert_eq!(
            describe_option("--expand"),
            Some("Expand file variables and pretty-print")
        );
        assert_eq!(describe_option("--nope"), None);
    }

    #[test]
    fn help_is_a_registered_verb() {
        assert_eq!(Verb::parse("help"), Some(Verb::Help));
        assert!(VERBS.iter().any(|info| info.name == "help"));
    }
}
