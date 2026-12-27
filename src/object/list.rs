//! `cli.alias.list`：列出合并空间里的别名，可只保留前 `limit` 条。
//!
//! 只有文本形态：这是给人读的清单，没有 JSON 形态。

use colored::Colorize;

use super::params::{Param, Parsed};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::output::list;
use crate::resolve;
use crate::utils::io::write_stdout;

pub(super) const PARAMS: &[Param] = &[Param::optional("limit", "number")];

/// 省略 `limit` 输出全部；给了正整数只保留前 N 条。
pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let limit = match parsed.get("limit") {
        Some(raw) => Some(parse_limit(raw)?),
        None => None,
    };
    report(limit, layout)?;
    Ok(Outcome::Done)
}

fn parse_limit(raw: &str) -> Result<usize, String> {
    match raw.parse::<usize>() {
        Ok(limit) if limit > 0 => Ok(limit),
        _ => Err(trf!(
            "alias.list takes a positive integer for limit, got {:?}",
            "alias.list 的 limit 只接受正整数，得到 {:?}",
            raw
        )),
    }
}

/// 输出合并空间的别名清单；`limit` 为 `Some` 时只保留前 N 条。
fn report(limit: Option<usize>, layout: &PathLayout) -> Result<(), String> {
    let loaded = resolve::load_merged_aliases_report(layout);
    let (lines, truncated) = match limit {
        Some(limit) => list::render_lines_with_limit(&loaded.merged, limit),
        None => (list::render_lines(&loaded.merged), false),
    };

    if lines.is_empty() {
        return write_stdout(format!("{}\n", tr!("none", "无").dimmed()).as_bytes());
    }

    let mut output = String::from("\n");
    output.push_str(&format!(
        "{}\n",
        tr!("Aliases in MergeSpace:", "合并空间里的别名:")
            .green()
            .bold()
    ));
    for line in &lines {
        output.push_str(line);
        output.push('\n');
    }
    if truncated {
        output.push_str(&format!(
            "  {}  {}\n",
            "...".dimmed(),
            tr!(
                "run `byk alias.list` to see all aliases",
                "运行 `byk alias.list` 查看全部别名"
            )
            .dimmed()
        ));
    }
    output.push('\n');
    write_stdout(output.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-list-test"),
            std::env::temp_dir().join("byk-object-list-alias"),
        )
    }

    #[test]
    fn limit_must_be_a_positive_integer() {
        assert_eq!(parse_limit("100").unwrap(), 100);
        for bad in ["0", "-1", "abc", "1.5", "-h"] {
            assert_eq!(
                parse_limit(bad).unwrap_err(),
                format!("alias.list takes a positive integer for limit, got {bad:?}")
            );
        }
    }

    #[test]
    fn limit_is_optional_and_can_be_named() {
        let parsed = crate::object::params::parse("cli.alias.list", PARAMS, &args(&[])).unwrap();
        assert_eq!(parsed.get("limit"), None);

        let parsed = crate::object::params::parse("cli.alias.list", PARAMS, &args(&["5"])).unwrap();
        assert_eq!(parsed.get("limit"), Some("5"));

        let parsed =
            crate::object::params::parse("cli.alias.list", PARAMS, &args(&["limit=5"])).unwrap();
        assert_eq!(parsed.get("limit"), Some("5"));
    }

    #[test]
    fn invalid_limit_fails_before_printing() {
        let error = run(
            &crate::object::params::parse("cli.alias.list", PARAMS, &args(&["0"])).unwrap(),
            &layout(),
        )
        .err()
        .unwrap();
        assert_eq!(
            error,
            "alias.list takes a positive integer for limit, got \"0\""
        );
    }
}
