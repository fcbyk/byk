//! `byk <group>` 的子别名清单。
//!
//! 整页的渲染在 [`crate::dashboard`]：`-h` 与裸 `byk` 共用那一份，这里只管分组。

use colored::Colorize;

use crate::alias_list;
use crate::model::MergedConfig;

/// 直接执行分组时的子别名清单：标题换成 `Usage:` + 分组路径，子项标题换成
/// `Sub Aliases:`，条目本身与那一页共用同一套渲染。
pub fn render_group(path: &str, children: &MergedConfig) {
    let lines = alias_list::render_lines(children);

    println!();
    println!(
        "{} byk {} [SUB_ALIAS] [ARGS]...",
        "Usage:".green().bold(),
        path
    );
    if !lines.is_empty() {
        println!();
        println!("{}", "Sub Aliases:".green().bold());
        for line in &lines {
            println!("{}", line);
        }
    }
    println!();
}
