//! 组合根：全局选项、__api__、仪表盘与别名调用的路由。

use crate::alias::{self, RunOutcome};
use crate::api;
use crate::cli::{Cli, Commands};
use crate::dashboard::{self, Mode};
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
    if cli.help {
        return dashboard::run(layout, Mode::Full);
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
    // 裸调用是同一页的仪表盘形态：`-h` 有的它都有，只是装饰服从设置。
    if cli.trailing.is_empty() {
        return dashboard::run(layout, Mode::Dashboard);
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
