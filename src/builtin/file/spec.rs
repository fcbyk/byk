//! `byk alias.file` 的共享语法：目标解析、verb/option 注册表。
//!
//! 路由层与各动词共用这里，避免互相依赖。

use crate::i18n::{Text, tr, trf};
use crate::model::{PathLayout, Scope};
use crate::resolve::validate_filename;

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

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UsageError {
    UnknownVerb(String),
    InvalidStem(String),
    /// `@` 左侧像域名，却不是任何域的前缀。
    UnknownDomain(String),
    /// `@` 左侧同时是多个域名的前缀；`matches` 是完整域名，供报错列候选。
    AmbiguousDomain {
        head: String,
        matches: Vec<String>,
    },
    /// 位置参数不是文件地址。
    UnknownTarget(String),
}

impl UsageError {
    pub(crate) fn render(&self, token: &str, layout: &PathLayout) -> String {
        match self {
            Self::UnknownVerb(verb) => trf!(
                "{}\nHint: to run an alias from this file, use --scope {} <key>",
                "{}\n提示：要运行这个文件里的别名，请用 --scope {} <key>",
                unknown_verb_message(verb),
                token
            ),
            Self::InvalidStem(stem) => invalid_stem_message(stem),
            Self::UnknownDomain(head) => trf!(
                "Unknown domain: {}@\nAvailable: {}",
                "未知域：{}@\n可选：{}",
                head,
                layout.domains().tokens()
            ),
            Self::AmbiguousDomain { head, matches } => trf!(
                "Ambiguous domain: {}@\nMatches: {}\nHint: write the full name",
                "域名有歧义：{}@\n匹配：{}\n提示：写出完整名称",
                head,
                matches.join(", ")
            ),
            Self::UnknownTarget(token) if token.contains('.') => trf!(
                "Unknown target: {:?}\nHint: leave off the key to address the file",
                "未知目标：{:?}\n提示：去掉 key 才是文件地址",
                token
            ),
            Self::UnknownTarget(token) => trf!(
                "Unknown target: {:?}\nHint: address it as {}",
                "未知目标：{:?}\n提示：写法为 {}",
                token,
                named_forms(layout)
            ),
        }
    }
}

/// 带文件名的地址写法，顺序与域名表一致。
fn named_forms(layout: &PathLayout) -> String {
    let mut forms = vec![format!("{}@<name>", Scope::Work.name())];
    forms.extend(
        layout
            .domains()
            .names()
            .map(|name| format!("{}@<name>", name)),
    );
    forms.join(tr!(" or ", " 或 "))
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

/// `work@file` / `alias@file` 的文件地址；带点号的是别名 key，返回 `None`。
pub(crate) fn split_head<'a>(layout: &PathLayout, token: &'a str) -> Option<(Scope, &'a str)> {
    let (scope, rest) = layout.domains().parse(token)?;
    if rest.contains('.') {
        return None;
    }
    Some((scope, rest))
}

/// 解析 `byk alias.file <target> [command] [args...]` 的文件地址与动词。
///
/// 第一个参数是动词；缺省动词、`-h` / `--help`、以及动词后的帮助开关都走帮助。
pub(crate) fn parse(
    layout: &PathLayout,
    token: &str,
    args: &[String],
) -> Result<Invocation, UsageError> {
    // 歧义只在全名没命中时成立；先判歧义再切头，免得落到未知动词。
    if let Some((head, matches)) = layout.domains().ambiguous_prefix(token) {
        return Err(UsageError::AmbiguousDomain {
            head: head.to_string(),
            matches: matches.into_iter().map(str::to_string).collect(),
        });
    }

    let Some((scope, stem)) = split_head(layout, token) else {
        if let Some(head) = layout.domains().unknown_prefix(token) {
            return Err(UsageError::UnknownDomain(head.to_string()));
        }
        return Err(UsageError::UnknownTarget(token.to_string()));
    };

    if !validate_filename(stem) {
        return Err(UsageError::InvalidStem(stem.to_string()));
    }

    let build = |verb: Verb, args: Vec<String>| Invocation {
        scope: scope.clone(),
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
    use std::path::PathBuf;

    /// 两个互为前缀的域：`abc` 与 `abcde`。
    fn layout() -> PathLayout {
        let mut layout = PathLayout::from_dirs(
            PathBuf::from("/tmp/byk-test"),
            PathBuf::from("/tmp/byk-test/alias"),
        );
        for name in ["abc", "abcde"] {
            layout
                .domains_mut()
                .insert(name, PathBuf::from(format!("/tmp/{name}")), true);
        }
        layout
    }

    #[test]
    fn ambiguous_scope_is_reported_with_the_candidates() {
        match parse(&layout(), "ab@ops", &[]) {
            Err(UsageError::AmbiguousDomain { head, matches }) => {
                assert_eq!(head, "ab");
                assert_eq!(matches, vec!["abc".to_string(), "abcde".to_string()]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn full_name_wins_over_its_own_prefix() {
        match parse(&layout(), "abc@ops", &[]) {
            Ok(command) => {
                assert_eq!(command.scope, Scope::Named("abc".into()));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn ambiguous_scope_message_lists_candidates() {
        let error = UsageError::AmbiguousDomain {
            head: "ab".into(),
            matches: vec!["abc".into(), "abcde".into()],
        };

        assert_eq!(
            error.render("ab@ops", &layout()),
            "Ambiguous domain: ab@\nMatches: abc, abcde\nHint: write the full name"
        );
    }

    #[test]
    fn a_plain_word_is_not_a_target() {
        let error = parse(&layout(), "ops", &["init".to_string()]).unwrap_err();

        assert_eq!(error, UsageError::UnknownTarget("ops".into()));
        assert_eq!(
            error.render("ops", &layout()),
            "Unknown target: \"ops\"\nHint: address it as work@<name> or abc@<name> or abcde@<name> or alias@<name>"
        );
    }

    #[test]
    fn a_dotted_address_points_at_a_key_not_a_target() {
        let error = parse(&layout(), "alias@ops.init", &[]).unwrap_err();

        assert_eq!(
            error.render("alias@ops.init", &layout()),
            "Unknown target: \"alias@ops.init\"\nHint: leave off the key to address the file"
        );
    }
}
