//! `byk file` 的共享语法：目标解析、verb/option 注册表。
//!
//! 路由层与各动词共用这里，避免互相依赖。

use crate::model::{PathLayout, Scope};
use crate::resolve::validate_filename;

/// `deps` 的子命令与说明；顺序即帮助、错误提示与补全顺序。
pub(crate) const SUBCOMMANDS: [(&str, &str); 3] = [
    (
        "install",
        "Install the declared files, pip and npm packages",
    ),
    ("uninstall", "Remove this file's dependency directory"),
    ("status", "Show what is declared, installed, or stale"),
];

pub(crate) fn subcommand_names() -> impl Iterator<Item = &'static str> {
    SUBCOMMANDS.iter().map(|(name, _)| *name)
}

pub(crate) fn describe_subcommand(name: &str) -> Option<&'static str> {
    SUBCOMMANDS
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, description)| *description)
}

/// `file` 的两种非别名目标：byk 自己的文件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Special {
    Config,
    Tap,
    Shell,
}

/// 特殊目标的名单与一句话说明；顺序即帮助与补全顺序。
///
/// 说明只够补全一行用，帮助页那几行由 `help` 自己拼——那里还要带上文件路径与动词。
pub(crate) const SPECIAL: &[(&str, &str)] = &[
    ("config", "byk settings"),
    ("tap", "tap repositories"),
    ("shell", "your shell's startup file"),
];

/// 只认全名：`conf` / `sh` 仍是别名查找里的普通词，不是目标缩写。
pub(crate) fn special(token: &str) -> Option<Special> {
    match token {
        "config" => Some(Special::Config),
        "tap" => Some(Special::Tap),
        "shell" => Some(Special::Shell),
        _ => None,
    }
}

/// 目标行的说明：`work@<name>` 这类地址没有固定的说明，只有 `config` / `shell` 有。
pub(crate) fn describe_target(name: &str) -> Option<&'static str> {
    SPECIAL
        .iter()
        .find(|(target, _)| *target == name)
        .map(|(_, description)| *description)
}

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
    /// 位置参数既不是文件地址，也不是 `config` / `shell`。
    UnknownTarget(String),
}

impl UsageError {
    pub(crate) fn render(&self, token: &str, layout: &PathLayout) -> String {
        match self {
            Self::UnknownVerb(verb) => format!(
                "{}\nHint: to run an alias from this file, use --scope {} <key>",
                unknown_verb_message(verb),
                token
            ),
            Self::InvalidStem(stem) => invalid_stem_message(stem),
            Self::UnknownDomain(head) => {
                format!(
                    "Unknown domain: {}@\nAvailable: {}",
                    head,
                    layout.domains().tokens()
                )
            }
            Self::AmbiguousDomain { head, matches } => format!(
                "Ambiguous domain: {}@\nMatches: {}\nHint: write the full name",
                head,
                matches.join(", ")
            ),
            Self::UnknownTarget(token) if token.contains('.') => format!(
                "Unknown target: {:?}\nHint: leave off the key to address the file",
                token
            ),
            Self::UnknownTarget(token) => format!(
                "Unknown target: {:?}\nHint: address it as {} or {}",
                token,
                named_forms(layout),
                special_forms()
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
    forms.join(" or ")
}

/// 非别名的两种目标：`config` / `shell`。
fn special_forms() -> String {
    SPECIAL
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(" / ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    Init,
    Destroy,
    Clear,
    Set,
    Add,
    Remove,
    Json,
    Path,
    Rename,
    Clone,
    Merge,
    Link,
    Deps,
    Help,
}

pub(crate) struct VerbInfo {
    pub(crate) name: &'static str,
    pub(crate) verb: Verb,
    pub(crate) description: &'static str,
    /// 位置参数片段；`[options]` 由是否有选项自动追加。
    pub(crate) usage: &'static str,
}

/// 已注册的动词；顺序即错误提示、补全与帮助输出顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "init",
        verb: Verb::Init,
        description: "Create this alias file",
        usage: "",
    },
    VerbInfo {
        name: "destroy",
        verb: Verb::Destroy,
        description: "Delete this alias file",
        usage: "",
    },
    VerbInfo {
        name: "clear",
        verb: Verb::Clear,
        description: "Reset this alias file to an empty object",
        usage: "",
    },
    VerbInfo {
        name: "set",
        verb: Verb::Set,
        description: "Create or update an alias",
        usage: "[key]",
    },
    VerbInfo {
        name: "add",
        verb: Verb::Add,
        description: "Add a Python or Node.js script as an alias",
        usage: "<source>",
    },
    VerbInfo {
        name: "remove",
        verb: Verb::Remove,
        description: "Remove an alias or group",
        usage: "<key>",
    },
    VerbInfo {
        name: "json",
        verb: Verb::Json,
        description: "Show this alias file's JSON",
        usage: "",
    },
    VerbInfo {
        name: "path",
        verb: Verb::Path,
        description: "Print this alias file's absolute path",
        usage: "",
    },
    VerbInfo {
        name: "rename",
        verb: Verb::Rename,
        description: "Rename this alias file",
        usage: "<new-name>",
    },
    VerbInfo {
        name: "clone",
        verb: Verb::Clone,
        description: "Copy a local or remote alias file into this file",
        usage: "<source>",
    },
    VerbInfo {
        name: "merge",
        verb: Verb::Merge,
        description: "Merge another alias file's top-level aliases into this file",
        usage: "<source>",
    },
    VerbInfo {
        name: "link",
        verb: Verb::Link,
        description: "Point this file at another alias file",
        usage: "<target>",
    },
    VerbInfo {
        name: "deps",
        verb: Verb::Deps,
        description: "Install, uninstall, or inspect this file's dependencies",
        usage: "[COMMAND]",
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
    pub(crate) description: &'static str,
}

/// 每个动词自己的选项；顺序即补全与帮助输出顺序。
pub(crate) const OPTIONS: &[OptionInfo] = &[
    OptionInfo {
        verb: Verb::Init,
        flag: "--link",
        syntax: "--link",
        description: "Create as a link to another alias file",
    },
    OptionInfo {
        verb: Verb::Destroy,
        flag: "--yes",
        syntax: "--yes",
        description: "Skip confirmation",
    },
    OptionInfo {
        verb: Verb::Clear,
        flag: "--yes",
        syntax: "--yes",
        description: "Skip confirmation",
    },
    OptionInfo {
        verb: Verb::Json,
        flag: "--expand",
        syntax: "--expand",
        description: "Expand file variables and pretty-print",
    },
    OptionInfo {
        verb: Verb::Json,
        flag: "--no-check",
        syntax: "--no-check",
        description: "Skip JSON validation and print raw",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--cmd",
        syntax: "--cmd <command>",
        description: "Set the alias command",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--cwd",
        syntax: "--cwd <path>",
        description: "Set the working directory",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--mode",
        syntax: "--mode <mode>",
        description: "Set the execution mode",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--desc",
        syntax: "--desc <text>",
        description: "Set the description",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--recursive",
        syntax: "--recursive",
        description: "Allow re-entry on the call chain",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--no-recursive",
        syntax: "--no-recursive",
        description: "Remove the recursive flag",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--private",
        syntax: "--private",
        description: "Keep this file or alias out of merged lookup",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--no-private",
        syntax: "--no-private",
        description: "Expose it to merged lookup again",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--unset",
        syntax: "--unset <fields>",
        description: "Remove metadata fields",
    },
    OptionInfo {
        verb: Verb::Set,
        flag: "--paths",
        syntax: "--paths <dir>",
        description: "Prepend directories to PATH (omit key)",
    },
    OptionInfo {
        verb: Verb::Add,
        flag: "--as",
        syntax: "--as <key>",
        description: "Set the alias key; defaults to the file name",
    },
    OptionInfo {
        verb: Verb::Add,
        flag: "--desc",
        syntax: "--desc <text>",
        description: "Set the description",
    },
    OptionInfo {
        verb: Verb::Clone,
        flag: "--tap",
        syntax: "-t, --tap <spec>",
        description: "Resolve a key from a local or GitHub byk.tap.json index",
    },
    OptionInfo {
        verb: Verb::Clone,
        flag: "--deps",
        syntax: "-d, --deps",
        description: "Also install the cloned file's dependencies",
    },
    OptionInfo {
        verb: Verb::Merge,
        flag: "--tap",
        syntax: "-t, --tap <spec>",
        description: "Resolve a key from a local or GitHub byk.tap.json index",
    },
    OptionInfo {
        verb: Verb::Deps,
        flag: "--force",
        syntax: "--force",
        description: "Reinstall dependencies from source (install)",
    },
    OptionInfo {
        verb: Verb::Deps,
        flag: "--yes",
        syntax: "--yes",
        description: "Skip the uninstall confirmation",
    },
];

/// 选项别名：短写 → 完整 flag；帮助里的展示由 `syntax` 负责。
pub(crate) const OPTION_ALIASES: &[(&str, &str)] = &[("-t", "--tap"), ("-d", "--deps")];

impl Verb {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        VERBS
            .iter()
            .find(|info| info.name == raw)
            .map(|info| info.verb)
    }
}

pub(crate) fn invalid_stem_message(stem: &str) -> String {
    format!(
        "Invalid file name: {:?}\nHint: file name cannot contain `.`, `@`, `/` or spaces",
        stem
    )
}

fn verb_names() -> Vec<&'static str> {
    VERBS.iter().map(|info| info.name).collect()
}

pub(crate) fn unknown_verb_message(verb: &str) -> String {
    format!(
        "Unknown command: {:?}\nAvailable: {}",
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

/// 解析 `byk file <target> [command] [args...]` 的文件地址与动词。
///
/// `config` / `shell` 是另外两种目标，在进这里之前就被路由接走了。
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
        .map(|info| info.description)
}

pub(crate) fn describe_option(flag: &str) -> Option<&'static str> {
    let canonical = OPTION_ALIASES
        .iter()
        .find(|(alias, _)| *alias == flag)
        .map(|(_, flag)| *flag)
        .unwrap_or(flag);

    OPTIONS
        .iter()
        .find(|info| info.flag == canonical)
        .map(|info| info.description)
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
            "Unknown target: \"ops\"\nHint: address it as work@<name> or abc@<name> or abcde@<name> or alias@<name> or config / tap / shell"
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

    #[test]
    fn special_targets_are_recognized_by_exact_name() {
        assert_eq!(special("config"), Some(Special::Config));
        assert_eq!(special("shell"), Some(Special::Shell));
        // 缩写在别名查找里可能是个正常词，不能顺带当成目标
        assert_eq!(special("conf"), None);
        assert_eq!(describe_target("config"), Some("byk settings"));
        assert_eq!(describe_target("work@ops"), None);
    }
}
