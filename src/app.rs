//! 组合根：把解析好的 [`Route`] 接到对应的页面或命令。

use crate::alias;
use crate::builtin;
use crate::cli::{Cli, Route};
use crate::i18n::trf;
use crate::integrity;
use crate::model::{PathLayout, build_file_key};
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

        // 首词是文件地址：点后面是文件对象方法，没点则换掉查找的根。
        Route::Scope { file, method, args } => match resolve::parse_scope(layout, file) {
            Some((scope, stem)) => match method {
                Some(method) => finish(
                    builtin::file::run_method(&scope, &stem, method, args, layout)
                        .map(|()| Outcome::Done),
                ),
                None => {
                    let check = integrity::check_scope(layout, &scope, &stem);
                    if let Some(message) = integrity::report::scope_block(&check) {
                        eprintln!("{message}");
                        1
                    } else {
                        let file_key = build_file_key(&stem, &scope);
                        finish(alias::run_scoped(&file_key, args, layout))
                    }
                }
            },
            None => {
                eprintln!("{}", resolve::scope_error(layout, file));
                1
            }
        },

        // `-c` 是内置命令的唯一入口，名字不命中就报错，回落由 `builtin` 自己拒绝。
        Route::CommandUsage => output::page::render_command_usage(&builtin::all()),
        Route::Command { name, args } => finish(builtin::run(name, args, layout)),

        Route::UnknownOption { option } => {
            eprintln!("{}", trf!("Unknown option: {}", "未知选项：{}", option));
            1
        }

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
