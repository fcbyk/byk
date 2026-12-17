//! `print` 的请求表：名字、完整用法与一句话说明。
//!
//! 表而不是裸 `match`：索引页、逐请求页、补全与分发共用同一份名单。

use crate::i18n::{Text, tr};

pub(crate) struct RequestInfo {
    pub(crate) name: &'static str,
    /// 逐请求帮助页与错误提示里的完整用法；索引页只写名字。
    pub(crate) usage: Text,
    pub(crate) description: Text,
}

/// 全部请求；顺序即索引页各分组内的顺序。
pub(crate) const REQUESTS: &[RequestInfo] = &[
    RequestInfo {
        name: "paths",
        usage: Text::new("[<name>] [--json]", "[<name>] [--json]"),
        description: Text {
            en: "CLI directories and alias files; <name> prints one bare path",
            zh: "CLI 目录与别名文件；<name> 打印单个裸路径",
        },
    },
    RequestInfo {
        name: "resolve",
        usage: Text::new(
            "[--scope <file>] [--json] <key> [args...]",
            "[--scope <file>] [--json] <键> [参数...]",
        ),
        description: Text {
            en: "What an alias would run, without running it",
            zh: "查看别名会运行什么，但不实际运行",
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

/// `--json` 这个开关与它的说明：`print` 的每个请求都有两种形态。
pub(crate) fn json_option() -> (&'static str, &'static str) {
    (
        "--json",
        tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        ),
    )
}

/// 逐请求页与补全共用的开关表。
pub(crate) fn options(name: &str) -> Vec<(String, &'static str)> {
    let mut options = Vec::new();
    if name == "resolve" {
        options.push((
            "--scope <file>".to_string(),
            tr!(
                "Resolve inside one alias file; everything after <key> goes to the alias",
                "只在一个别名文件里解析；<键> 之后的参数都传给别名"
            ),
        ));
    }
    let (flag, description) = json_option();
    options.push((flag.to_string(), description));
    options.push((
        "--help, -h".to_string(),
        tr!("Show this help", "显示此帮助"),
    ));
    options
}
