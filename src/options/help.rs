//! 分组落点的子别名清单。
//!
//! 首页在 [`crate::dashboard`]：只有那里读配置、扫别名。这里不碰环境，
//! 只负责把已解析出来的分组排成清单。

use colored::Colorize;

use crate::alias_list;
use crate::model::MergedConfig;

/// 直接执行分组时的子别名清单：标题换成 `Usage:` + 分组路径，子项标题换成
/// `Sub Aliases:`，条目本身与首页共用同一套渲染。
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
