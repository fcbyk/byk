//! 列出合并空间里的别名，供 `cli.alias.list` 输出清单。
//!
//! 默认全量输出；给一个数字只留前 N 条，并提示用无参调用看完整清单。
//! 只有文本形态：这是给人读的清单，没有 JSON 形态。参数校验在对象层。

use colored::Colorize;

use crate::i18n::tr;
use crate::model::PathLayout;
use crate::output::list;
use crate::resolve;
use crate::utils::io::write_stdout;

/// 输出合并空间的别名清单；`limit` 为 `Some` 时只保留前 N 条。
pub(crate) fn report(limit: Option<usize>, layout: &PathLayout) -> Result<(), String> {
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
