//! 组合根：把解析好的 [`Route`] 接到对应的页面或命令。

use crate::alias;
use crate::builtin;
use crate::cli::{Cli, Route};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::output;
use crate::resolve;

pub fn run(cli: &Cli, layout: &PathLayout) -> i32 {
    match &cli.route {
        // 两个早退选项都不吃参数：多写的词报错，而不是静默忽略。
        Route::Help { extra } => match extra_args(extra, "help") {
            Some(code) => code,
            None => output::page::run(layout, &builtin::commands(layout)),
        },
        Route::Version { extra } => match extra_args(extra, "version") {
            Some(code) => code,
            None => output::version::run(),
        },

        // `--scope` 换掉查找的根：给了文件就只查它，没给就报用法。
        Route::ScopeUsage => output::page::render_scope_usage(layout),
        Route::Scope { file, args } => match resolve::parse_scope_value(layout, file) {
            Some(file_key) => finish(alias::run_scoped(&file_key, args, layout)),
            None => {
                eprintln!(
                    "Invalid scope: {} (expected DOMAIN@NAME, e.g. work@hello)",
                    file
                );
                1
            }
        },

        // `-c` 是内置命令的显式入口，名字不命中就报错，回落由 `builtin` 自己拒绝。
        Route::CommandUsage => output::page::render_command_usage(builtin::all()),
        Route::Command { name, args } => finish(builtin::run_explicit(name, args, layout)),
        Route::Conflict => {
            eprintln!("--scope and --command cannot be combined");
            1
        }

        // 内置命令排在别名之前：同名的别名被遮蔽，不会两边都跑。
        // 关着的 `add` / `remove` 不注册，名字回到别名查找。
        Route::Builtin { name, args } => match builtin::run(name, args, layout) {
            Some(result) => finish(result),
            None => {
                let mut words = vec![(*name).to_string()];
                words.extend(args.iter().cloned());
                finish(alias::run(&words, layout))
            }
        },
        Route::Alias { words } => finish(alias::run(words, layout)),
    }
}

/// 命令结果的统一收尾：成功打印页面或返回退出码，失败只在这里输出一次。
fn finish(result: CommandResult) -> i32 {
    match result {
        Ok(Outcome::Done) => 0,
        Ok(Outcome::Exit(code)) => code,
        Ok(Outcome::Group(group)) => {
            output::page::render_group(&group.path, &group.children);
            0
        }
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

/// 早退选项后面多写的词：报错并给出退出码，而不是静默忽略。
fn extra_args(extra: &[String], name: &str) -> Option<i32> {
    if extra.is_empty() {
        return None;
    }
    eprintln!("{} takes no arguments", name);
    Some(1)
}
