//! `alias`：合并空间里的全部别名，打印给人看。
//!
//! 与 `-h` 的别名段同一套条目，但不列内置命令，也不受那一页的条数上限约束。

use colored::Colorize;

use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::output::list;
use crate::resolve;

use super::out;

pub(super) fn run(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    if let Some(extra) = args.first() {
        return Err(trf!(
            "unexpected argument {:?} (takes no arguments)",
            "多余的参数 {:?}（不接受参数）",
            extra
        ));
    }

    let loaded = resolve::load_merged_aliases_report(layout);
    let lines = list::render_lines(&loaded.merged);

    if lines.is_empty() {
        return out(&format!("{}\n", tr!("none", "无").dimmed()));
    }

    let mut output = String::from("\n");
    output.push_str(&format!(
        "{}\n",
        tr!("Aliases in MergeSpace:", "合并空间里的别名：")
            .green()
            .bold()
    ));
    for line in &lines {
        output.push_str(line);
        output.push('\n');
    }
    output.push('\n');
    out(&output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_print_alias")
    }

    #[test]
    fn extra_arguments_are_refused() {
        let error = run(&["extra".to_string()], &layout()).unwrap_err();
        assert!(error.contains("takes no arguments"), "{error}");
    }
}
