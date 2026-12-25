//! `byk -c list`：列出合并空间里的别名。
//!
//! 默认全量输出；给一个数字只留前 N 条，并指向无参调用看完整清单。
//! 只有文本形态：这是给人读的清单，没有 JSON 形态。

use colored::Colorize;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::output::help::help_flag_candidates;
use crate::output::list;
use crate::resolve;
use crate::utils::io::write_stdout;

const USAGE: Text = Text::new("byk -c list [COUNT]", "byk -c list [数量]");

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// 只有一个可选计数，没有候选；`-` 开头时只补帮助开关。
pub(crate) fn complete(_args: &[String], partial: &str) -> Vec<String> {
    if partial.starts_with('-') {
        return help_flag_candidates(partial);
    }
    Vec::new()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((first, rest)) = args.split_first() else {
        return report(None, layout, "byk -c list");
    };

    if matches!(first.as_str(), "-h" | "--help") {
        if !rest.is_empty() {
            return Err(tr!("help takes no arguments", "help 不接受参数").to_string());
        }
        return write_stdout(help().as_bytes());
    }

    if first == "--json" {
        return Err(tr!("list has no JSON form", "list 没有 JSON 形态").to_string());
    }
    if first.starts_with('-') {
        return Err(trf!(
            "Unknown option: {}\nHint: run `byk -c list -h`",
            "未知选项：{}\n提示：运行 `byk -c list -h`",
            first
        ));
    }
    if let Some(extra) = rest.first() {
        return Err(trf!(
            "`list` takes at most one count, got an extra: {}",
            "`list` 最多接受一个数量，多出：{}",
            extra
        ));
    }

    report(Some(parse_count(first)?), layout, "byk -c list")
}

/// 输出合并空间的别名清单；`command` 决定截断提示里指向哪个入口（`-c list` 或 `cli.alias.list`）。
pub(crate) fn report(
    limit: Option<usize>,
    layout: &PathLayout,
    command: &str,
) -> Result<(), String> {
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
            trf!(
                "run `{}` to see all aliases",
                "运行 `{}` 查看全部别名",
                command
            )
            .dimmed()
        ));
    }
    output.push('\n');
    write_stdout(output.as_bytes())
}

fn parse_count(token: &str) -> Result<usize, String> {
    match token.parse::<usize>() {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(trf!(
            "Invalid count: {}\nHint: pass a positive integer, e.g. `byk -c list 100`",
            "无效数量：{}\n提示：传一个正整数，如 `byk -c list 100`",
            token
        )),
    }
}

fn help() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "List every alias in the merge space.\n\nWithout COUNT the list is never truncated.\n\n",
        "列出合并空间里的全部别名。\n\n不给数量时永远输出全量。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&format!(
        "  {}  {}\n",
        tr!("COUNT", "数量").cyan().bold(),
        tr!("Keep only the first COUNT entries", "只保留前 COUNT 个条目")
    ));
    output.push('\n');
    output.push_str(&crate::output::table::section(
        tr!("Options:", "选项:"),
        &[(
            "--help, -h".to_string(),
            tr!("Show this help", "显示此帮助"),
        )],
    ));
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn count_must_be_a_positive_integer() {
        assert_eq!(parse_count("100").unwrap(), 100);
        for bad in ["0", "-1", "abc", "1.5"] {
            assert!(parse_count(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn extra_positionals_are_refused() {
        let layout = PathLayout::with_name("fcbyk_test_list_args");
        let error = run(&args(&["1", "2"]), &layout).unwrap_err();
        assert!(error.contains("takes at most one count"), "{error}");
    }

    #[test]
    fn json_is_refused_with_its_own_message() {
        let layout = PathLayout::with_name("fcbyk_test_list_json");
        let error = run(&args(&["--json"]), &layout).unwrap_err();
        assert_eq!(error, "list has no JSON form");
    }

    #[test]
    fn unknown_options_name_the_flag() {
        let layout = PathLayout::with_name("fcbyk_test_list_option");
        let error = run(&args(&["--bogus"]), &layout).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
    }

    #[test]
    fn help_takes_no_arguments() {
        let layout = PathLayout::with_name("fcbyk_test_list_help");
        let error = run(&args(&["-h", "extra"]), &layout).unwrap_err();
        assert_eq!(error, "help takes no arguments");
    }

    #[test]
    fn completion_offers_help_flags_only() {
        assert_eq!(complete(&[], "-"), vec!["--help", "-h"]);
        assert!(complete(&[], "1").is_empty());
    }
}
