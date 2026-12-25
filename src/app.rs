//! 组合根：把解析好的 [`Route`] 接到对应的页面或命令。

use crate::alias;
use crate::builtin;
use crate::cli::{Cli, Route};
use crate::i18n::{tr, trf};
use crate::integrity;
use crate::model::{PathLayout, build_file_key};
use crate::object;
use crate::outcome::{CommandResult, Outcome};
use crate::output;
use crate::resolve;

pub fn run(cli: &Cli, layout: &PathLayout) -> i32 {
    match &cli.route {
        // 两个早退选项都不吃参数：多写的词报错，而不是静默忽略。
        Route::Help { extra } => match extra_args(extra, "help") {
            Some(code) => code,
            None => output::page::run(layout),
        },
        Route::Version { extra } => match extra_args(extra, "version") {
            Some(code) => code,
            None => output::version::run(),
        },

        // `--scope` 换掉查找的根：给了文件就只查它，没给就报用法。
        Route::ScopeUsage => output::page::render_scope_usage(layout),
        Route::Scope { file, args } => match resolve::parse_scope(layout, file) {
            Some((scope, stem)) => {
                let check = integrity::check_scope(layout, &scope, &stem);
                if let Some(message) = integrity::report::scope_block(&check) {
                    eprintln!("{message}");
                    1
                } else {
                    let file_key = build_file_key(&stem, &scope);
                    finish(alias::run_scoped(&file_key, args, layout))
                }
            }
            None => {
                eprintln!(
                    "{}",
                    trf!(
                        "Invalid scope: {} (expected DOMAIN@NAME, e.g. work@hello)",
                        "无效作用域：{}（应为 DOMAIN@NAME，例如 work@hello）",
                        file
                    )
                );
                1
            }
        },

        // `-c` 是内置命令的唯一入口，名字不命中就报错，回落由 `builtin` 自己拒绝。
        Route::CommandUsage => output::page::render_command_usage(&builtin::all()),
        Route::Command { name, args } => finish(builtin::run(name, args, layout)),
        Route::Conflict => {
            eprintln!(
                "{}",
                tr!(
                    "--scope and -c cannot be combined",
                    "--scope 与 -c 不能同时使用"
                )
            );
            1
        }

        Route::UnknownOption { option } => {
            eprintln!("{}", trf!("Unknown option: {}", "未知选项：{}", option));
            1
        }

        // `cli.<object>...`：对象路由不碰别名查找，也不做别名完整性检查。
        Route::Object { segments, args } => finish(object::run(segments, args, layout)),

        Route::Alias { words } => {
            let check = integrity::check_full(layout);
            if let Some(message) = integrity::report::route_block(&check) {
                eprintln!("{message}");
                1
            } else {
                finish(alias::run(words, layout))
            }
        }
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
    eprintln!("{}", trf!("{} takes no arguments", "{} 不接受参数", name));
    Some(1)
}
