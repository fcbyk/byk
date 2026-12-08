//! `print` 的请求表：名字、输出形态、完整用法与一句话说明。
//!
//! 表而不是裸 `match`：索引页、逐请求页、补全与分发共用同一份名单。

/// 一个请求的输出形态。
///
/// `--json` 只属于 `Report`：它有两套形态可切换。`Direct` 只有一种，
/// 再要求 JSON 就是要求把脚本文本或逐行候选包一层，所以那里 `--json` 是错误。
///
/// `paths <name>` 是一个例外：它从 `Report` 请求里取一个裸值，
/// 由 [`crate::builtin::print::paths`] 自己拒绝 `--json`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    /// 多字段结果：文本给人读，`--json` 给程序读。
    Report,
    /// 只有一种形态：人读的清单、脚本文本或逐行候选。
    Direct,
}

impl Shape {
    /// 索引页的分组标题。
    pub(crate) fn heading(self) -> &'static str {
        match self {
            Self::Report => "Reports — text by default, --json for the same data:",
            Self::Direct => "Direct — one output form only, no --json:",
        }
    }
}

pub(crate) struct RequestInfo {
    pub(crate) name: &'static str,
    pub(crate) shape: Shape,
    /// 逐请求帮助页与错误提示里的完整用法；索引页只写名字。
    pub(crate) usage: &'static str,
    pub(crate) description: &'static str,
}

/// 全部请求；顺序即索引页各分组内的顺序。
pub(crate) const REQUESTS: &[RequestInfo] = &[
    RequestInfo {
        name: "alias",
        shape: Shape::Direct,
        usage: "",
        description: "Every alias in the merged space, with descriptions",
    },
    RequestInfo {
        name: "paths",
        shape: Shape::Report,
        usage: "[<name>] [--json]",
        description: "CLI directories and alias files; <name> prints one bare path",
    },
    RequestInfo {
        name: "check",
        shape: Shape::Report,
        usage: "[--json]",
        description: "Alias file diagnostics; problems exit 1",
    },
    RequestInfo {
        name: "resolve",
        shape: Shape::Report,
        usage: "[--scope <file>] [--json] <key> [args...]",
        description: "What an alias would run, without running it",
    },
    RequestInfo {
        name: "candidates",
        shape: Shape::Direct,
        usage: "[--with-descriptions] [--after-space] <words...>",
        description: "Completion candidates, one per line",
    },
    RequestInfo {
        name: "completion",
        shape: Shape::Direct,
        usage: "<shell>",
        description: "Shell registration script",
    },
];

pub(crate) fn find(name: &str) -> Option<&'static RequestInfo> {
    REQUESTS.iter().find(|info| info.name == name)
}

/// 补全说明：请求名与 `--json`。
pub(crate) fn describe(name: &str) -> Option<&'static str> {
    find(name).map(|info| info.description)
}

/// `path <name>` 的取值，顺序即错误提示里的顺序。
pub(crate) const PATH_NAMES: &[&str] = &["root", "alias", "workdir", "config"];

/// `path <name>` 的补全说明，与上面的名单一一对应。
pub(crate) const PATH_DESCRIPTIONS: &[(&str, &str)] = &[
    ("root", "The CLI home, ~/.byk"),
    ("alias", "The default alias directory"),
    ("workdir", "The working directory"),
    ("config", "The byk settings file"),
];

/// `completion <shell>` 的取值。
pub(crate) const SHELLS: &[&str] = &["zsh", "bash", "fish", "powershell"];

/// `--json` 的说明：只有报告类挂得上它。
pub(crate) const JSON_OPTION: (&str, &str) =
    ("--json", "Print the same data as JSON instead of text");

/// 逐请求页与补全共用的开关表；报告类多一行 `--json`。
pub(crate) fn options(name: &str) -> Vec<(String, &'static str)> {
    let mut options = Vec::new();
    match name {
        "resolve" => options.push((
            "--scope <file>".to_string(),
            "Resolve inside one alias file; everything after <key> goes to the alias",
        )),
        "candidates" => {
            options.push((
                "--with-descriptions".to_string(),
                "Append a tab-separated hint after each candidate",
            ));
            options.push((
                "--after-space".to_string(),
                "Treat the cursor as sitting after a space",
            ));
            options.push((
                "--delegate".to_string(),
                "Hand a trailing-passthrough alias to the target command (zsh)",
            ));
        }
        _ => {}
    }
    if find(name).is_some_and(|info| info.shape == Shape::Report) {
        options.push((JSON_OPTION.0.to_string(), JSON_OPTION.1));
    }
    options.push(("--help, -h".to_string(), "Show this help"));
    options
}
