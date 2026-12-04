//! 组合根：首 token 的三分支路由，以及各空间内部的下钻。

use crate::alias::{self, RunOutcome};
use crate::api;
use crate::builtin;
use crate::cli::{Cli, Commands};
use crate::dashboard;
use crate::filecmd;
use crate::model::PathLayout;
use crate::options;

pub fn run(cli: &Cli, layout: &PathLayout) -> i32 {
    if let Some(Commands::Api { request }) = &cli.command {
        api::dispatch(request, layout);
        return 0;
    }

    dispatch(cli, layout)
}

fn dispatch(cli: &Cli, layout: &PathLayout) -> i32 {
    // 首 token 精确等于 `-` 就是内置空间，后面的 token 归命令自己。
    if cli.trailing.first().map(String::as_str) == Some("-") {
        return builtin::run(&cli.trailing[1..]);
    }

    if cli.help {
        return options::help::run();
    }
    if cli.check {
        if !cli.trailing.is_empty() {
            eprintln!("check takes no arguments");
            return 1;
        }
        return options::check::run(layout);
    }
    if cli.paths {
        return options::paths::run(layout);
    }
    if cli.version {
        return options::version::run();
    }
    // 裸调用是仪表盘：看有什么，不是看怎么用。
    if cli.trailing.is_empty() {
        return dashboard::run(layout);
    }

    let command_name = &cli.trailing[0];
    let command_args = &cli.trailing[1..];

    // 文件命令优先；未命中再走别名查找与执行（别名吃完整 trailing 做空格寻址）。
    if let Some(code) = filecmd::run(command_name, command_args, layout) {
        return code;
    }

    // 分组清单属于帮助渲染：这里接线，alias 不依赖 options。
    match alias::run(&cli.trailing, layout) {
        Ok(RunOutcome::Done) => 0,
        Ok(RunOutcome::Group(group)) => {
            options::help::render_group(&group.path, &group.children);
            0
        }
        Err(code) => code,
    }
}
