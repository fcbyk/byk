//! 组合根：全局选项、__api__、那一页与别名调用的路由。

use crate::alias::{self, RunOutcome};
use crate::api;
use crate::builtin;
use crate::cli::{Cli, Commands};
use crate::filecmd;
use crate::model::PathLayout;
use crate::options;
use crate::overview;

pub fn run(cli: &Cli, layout: &PathLayout) -> i32 {
    if let Some(Commands::Api { request }) = &cli.command {
        api::dispatch(request, layout);
        return 0;
    }

    dispatch(cli, layout)
}

fn dispatch(cli: &Cli, layout: &PathLayout) -> i32 {
    if cli.help {
        return overview::run(layout);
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
    // 裸调用就是 `byk -h`：没有第二种形态。
    if cli.trailing.is_empty() {
        return overview::run(layout);
    }

    let command_name = &cli.trailing[0];
    let command_args = &cli.trailing[1..];

    // 文件命令优先；未命中再走别名查找与执行（别名吃完整 trailing 做空格寻址）。
    if let Some(code) = filecmd::run(command_name, command_args, layout) {
        return code;
    }

    // 内置命令排在别名之前：同名的别名被遮蔽，不会两边都跑。
    if let Some(code) = builtin::run(command_name, command_args, layout) {
        return code;
    }

    // 分组清单属于帮助渲染：这里接线，alias 不依赖 options。
    match alias::run(&cli.trailing, layout) {
        Ok(RunOutcome::Done) => 0,
        Ok(RunOutcome::Group(group)) => {
            overview::render_group(&group.path, &group.children);
            0
        }
        Err(code) => code,
    }
}
