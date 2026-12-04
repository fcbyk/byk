//! 组合根：首 token 的三分支路由，以及各空间内部的下钻。

use crate::alias::{self, RunOutcome};
use crate::builtin;
use crate::dashboard;
use crate::model::PathLayout;
use crate::options;

pub fn run(args: &[String], layout: &PathLayout) -> i32 {
    // 首 token 精确等于 `-` 就是内置空间，后面的 token 归命令自己。
    if args.first().map(String::as_str) == Some("-") {
        return builtin::run(&args[1..], layout);
    }

    // 裸调用是首页：用法、域与别名都在这一页。
    if args.is_empty() {
        return dashboard::run(layout);
    }

    // 剩下两种落点：`<域>@<文件>` 的文件空间，与其余一切的合并空间。
    // 分组清单属于帮助渲染：这里接线，alias 不依赖 options。
    match alias::run(args, layout) {
        Ok(RunOutcome::Done) => 0,
        Ok(RunOutcome::Group(group)) => {
            options::help::render_group(&group.path, &group.children);
            0
        }
        Err(code) => code,
    }
}
