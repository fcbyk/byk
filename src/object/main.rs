//! `cli.main`：CLI 入口本身。
//!
//! 正常入口在 `main.rs` 先用 `strip_main_prefix` 剥掉开头的 `cli.main`（含 `c.ma` 等
//! 前缀写法）再路由，所以这个节点实际不可达；万一被绕过，输出一段提示彩蛋。

use super::params::{Param, Parsed};
use crate::i18n::tr;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const PARAMS: &[Param] = &[Param::rest("args", "string[]")];

pub(super) fn run(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(format!("{}\n", text()).as_bytes())?;
    Ok(Outcome::Done)
}

pub(super) fn text() -> String {
    tr!(
        "    _____  \n^..^     \\9\n(oo)_____/ \n   WW  WW\nThis branch should be unreachable\ncli.main should have been stripped at the entry, but you bypassed the entry filter and landed here\nPlease open an issue: https://github.com/fcbyk/byk/issues",
        "    _____  \n^..^     \\9\n(oo)_____/ \n   WW  WW\n这是一段逻辑不可达的输出\ncli.main 本应在入口被剥离，你绕过了入口过滤，路由到了这里\n欢迎开 issue：https://github.com/fcbyk/byk/issues"
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easter_egg_mentions_the_entry_and_issue_url() {
        let text = text();
        assert!(text.contains("cli.main"), "{text}");
        assert!(
            text.contains("https://github.com/fcbyk/byk/issues"),
            "{text}"
        );
    }

    #[test]
    fn main_accepts_rest_arguments() {
        let parsed = crate::object::params::parse(
            "cli.main",
            PARAMS,
            &["aaa".to_string(), "bbb".to_string()],
        )
        .unwrap();
        assert_eq!(parsed.rest(), &["aaa".to_string(), "bbb".to_string()]);
    }
}
