//! 组合根：全局选项、__api__、那一页与别名调用的路由。

use crate::alias::{self, RunOutcome};
use crate::api;
use crate::builtin;
use crate::cli::{Cli, Commands, ScopeArg};
use crate::model::PathLayout;
use crate::options;
use crate::overview;
use crate::resolve;

pub fn run(cli: &Cli, layout: &PathLayout) -> i32 {
    if let Some(Commands::Api { request }) = &cli.command {
        api::dispatch(request, layout);
        return 0;
    }

    dispatch(cli, layout)
}

fn dispatch(cli: &Cli, layout: &PathLayout) -> i32 {
    // 四个早退选项都不吃参数：多写的词报错，而不是静默忽略。
    if cli.help {
        if let Some(code) = extra_args(cli, "help") {
            return code;
        }
        return overview::run(layout);
    }
    if cli.check {
        if let Some(code) = extra_args(cli, "check") {
            return code;
        }
        return options::check::run(layout);
    }
    if cli.paths {
        if let Some(code) = extra_args(cli, "paths") {
            return code;
        }
        return options::paths::run(layout);
    }
    if cli.version {
        if let Some(code) = extra_args(cli, "version") {
            return code;
        }
        return options::version::run();
    }

    // `--scope` 换掉查找的根：给了文件就只查它，没给就报用法。
    match &cli.scope {
        ScopeArg::Missing => return overview::render_scope_usage(layout),
        ScopeArg::File(value) => {
            return match resolve::parse_scope_value(layout, value) {
                Some(file_key) => run_scoped(&file_key, &cli.trailing, layout),
                None => {
                    eprintln!(
                        "Invalid scope: {} (expected DOMAIN@NAME, e.g. work@hello)",
                        value
                    );
                    1
                }
            };
        }
        ScopeArg::Absent => {}
    }

    // 裸调用就是 `byk -h`：没有第二种形态。
    if cli.trailing.is_empty() {
        return overview::run(layout);
    }

    let command_name = &cli.trailing[0];
    let command_args = &cli.trailing[1..];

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

/// `--scope` 下只有别名：内置命令是全局的，不跟着缩进文件。
fn run_scoped(file_key: &str, tokens: &[String], layout: &PathLayout) -> i32 {
    match alias::run_scoped(file_key, tokens, layout) {
        Ok(RunOutcome::Done) => 0,
        Ok(RunOutcome::Group(group)) => {
            overview::render_group(&group.path, &group.children);
            0
        }
        Err(code) => code,
    }
}

/// 早退选项后面多写的词：报错并给出退出码，而不是静默忽略。
fn extra_args(cli: &Cli, name: &str) -> Option<i32> {
    if cli.trailing.is_empty() {
        return None;
    }
    eprintln!("{} takes no arguments", name);
    Some(1)
}
