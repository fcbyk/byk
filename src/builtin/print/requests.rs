//! `print` 的请求表：名字、输出形态、完整用法与一句话说明。
//!
//! 表而不是裸 `match`：索引页、逐请求页、补全与分发共用同一份名单。

use crate::i18n::{Text, tr};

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
            Self::Report => tr!(
                "Reports — text by default, --json for the same data:",
                "报告类——默认文本，加 --json 输出同样的数据:"
            ),
            Self::Direct => tr!(
                "Direct — one output form only, no --json:",
                "直出类——只有一种形态，不支持 --json:"
            ),
        }
    }
}

pub(crate) struct RequestInfo {
    pub(crate) name: &'static str,
    pub(crate) shape: Shape,
    /// 逐请求帮助页与错误提示里的完整用法；索引页只写名字。
    pub(crate) usage: Text,
    pub(crate) description: Text,
}

/// 全部请求；顺序即索引页各分组内的顺序。
pub(crate) const REQUESTS: &[RequestInfo] = &[
    RequestInfo {
        name: "alias",
        shape: Shape::Direct,
        usage: Text::new("", ""),
        description: Text {
            en: "Every alias in the merged space, with descriptions",
            zh: "合并空间里的全部别名及其说明",
        },
    },
    RequestInfo {
        name: "paths",
        shape: Shape::Report,
        usage: Text::new("[<name>] [--json]", "[<name>] [--json]"),
        description: Text {
            en: "CLI directories and alias files; <name> prints one bare path",
            zh: "CLI 目录与别名文件；<name> 打印单个裸路径",
        },
    },
    RequestInfo {
        name: "check",
        shape: Shape::Report,
        usage: Text::new("[--json]", "[--json]"),
        description: Text {
            en: "Alias file diagnostics; text mode exits 1 on problems",
            zh: "别名文件诊断；文本形态有问题时退出码 1",
        },
    },
    RequestInfo {
        name: "resolve",
        shape: Shape::Report,
        usage: Text::new(
            "[--scope <file>] [--json] <key> [args...]",
            "[--scope <file>] [--json] <键> [参数...]",
        ),
        description: Text {
            en: "What an alias would run, without running it",
            zh: "查看别名会运行什么，但不实际运行",
        },
    },
    RequestInfo {
        name: "candidates",
        shape: Shape::Direct,
        usage: Text::new(
            "[--with-descriptions] [--after-space] <words...>",
            "[--with-descriptions] [--after-space] <词...>",
        ),
        description: Text {
            en: "Completion candidates, one per line",
            zh: "补全候选，每行一个",
        },
    },
    RequestInfo {
        name: "completion",
        shape: Shape::Direct,
        usage: Text::new("<shell>", "<shell>"),
        description: Text {
            en: "Shell registration script",
            zh: "shell 注册脚本",
        },
    },
];

pub(crate) fn find(name: &str) -> Option<&'static RequestInfo> {
    REQUESTS.iter().find(|info| info.name == name)
}

/// 补全说明：请求名与 `--json`。
pub(crate) fn describe(name: &str) -> Option<&'static str> {
    find(name).map(|info| info.description.get())
}

/// `path <name>` 的取值，顺序即错误提示里的顺序。
pub(crate) const PATH_NAMES: &[&str] = &["root", "alias", "workdir", "config"];

/// `path <name>` 的补全说明，与上面的名单一一对应。
pub(crate) const PATH_DESCRIPTIONS: &[(&str, Text)] = &[
    (
        "root",
        Text {
            en: "The CLI home, ~/.byk",
            zh: "CLI 主目录，~/.byk",
        },
    ),
    (
        "alias",
        Text {
            en: "The default alias directory",
            zh: "默分别名目录",
        },
    ),
    (
        "workdir",
        Text {
            en: "The working directory",
            zh: "工作目录",
        },
    ),
    (
        "config",
        Text {
            en: "The byk settings file",
            zh: "byk 的设置文件",
        },
    ),
];

/// `completion <shell>` 的取值。
pub(crate) const SHELLS: &[&str] = &["zsh", "bash", "fish", "powershell"];

/// `--json` 这个开关与它的说明：只有报告类挂得上它。
pub(crate) fn json_option() -> (&'static str, &'static str) {
    (
        "--json",
        tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        ),
    )
}

/// 逐请求页与补全共用的开关表；报告类多一行 `--json`。
pub(crate) fn options(name: &str) -> Vec<(String, &'static str)> {
    let mut options = Vec::new();
    match name {
        "resolve" => options.push((
            "--scope <file>".to_string(),
            tr!(
                "Resolve inside one alias file; everything after <key> goes to the alias",
                "只在一个别名文件里解析；<键> 之后的参数都传给别名"
            ),
        )),
        "candidates" => {
            options.push((
                "--with-descriptions".to_string(),
                tr!(
                    "Append a tab-separated hint after each candidate",
                    "每个候选后附一段制表符分隔的说明"
                ),
            ));
            options.push((
                "--after-space".to_string(),
                tr!(
                    "Treat the cursor as sitting after a space",
                    "把光标视为停在一个空格之后"
                ),
            ));
            options.push((
                "--delegate".to_string(),
                tr!(
                    "Hand a trailing-passthrough alias to the target command (zsh)",
                    "把透传尾参的别名交给目标命令处理（zsh）"
                ),
            ));
        }
        _ => {}
    }
    if find(name).is_some_and(|info| info.shape == Shape::Report) {
        let (flag, description) = json_option();
        options.push((flag.to_string(), description));
    }
    options.push((
        "--help, -h".to_string(),
        tr!("Show this help", "显示此帮助"),
    ));
    options
}
