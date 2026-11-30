//! 组合根：全局选项、__api__ 与别名调用的路由。

use crate::alias::{self, RunOutcome};
use crate::api;
use crate::cli::{Cli, Commands};
use crate::filecmd;
use crate::model::PathLayout;
use crate::options;

pub fn run(cli: &Cli, option_specs: &[(String, String)], layout: &PathLayout) -> i32 {
    if let Some(Commands::Api { request }) = &cli.command {
        api::dispatch(request, layout);
        return 0;
    }

    dispatch(cli, option_specs, layout)
}

fn dispatch(cli: &Cli, option_specs: &[(String, String)], layout: &PathLayout) -> i32 {
    if cli.help {
        return options::help::run(layout, option_specs, banner_enabled(layout));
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
    if cli.trailing.is_empty() {
        return options::help::run(layout, option_specs, banner_enabled(layout));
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

/// 帮助页顶部的装饰框要不要画，由 `special@config banner` 决定。
///
/// 只在帮助路径上读配置：跑别名的时候不该为一个装饰框去碰磁盘。
fn banner_enabled(layout: &PathLayout) -> bool {
    filecmd::special::config::banner_enabled(layout)
}
