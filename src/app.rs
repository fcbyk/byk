//! 组合根：把解析好的 [`Route`] 接到对应的页面或命令。

use crate::alias;
use crate::builtin;
use crate::cli::{Cli, Route};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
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
        Route::ScopeUsage => output::page::render_scope_usage(),
        Route::Scope { file, args } => match resolve::parse_scope_value(file) {
            Some(file_key) => finish(alias::run_scoped(&file_key, args, layout)),
            None => invalid_scope(file),
        },

        // `--only-resolve`：只解析并打印 JSON，不执行；可与 `--scope` 搭配。
        Route::OnlyResolve { scope, words } => {
            let scope = match scope {
                Some(file) => match resolve::parse_scope_value(file) {
                    Some(file_key) => Some(file_key),
                    None => return invalid_scope(file),
                },
                None => None,
            };
            finish(alias::run_only_resolve(scope.as_deref(), words, layout))
        }
        Route::OnlyResolveMissingScopeFile => {
            eprintln!(
                "{}",
                tr!("missing <file> after --scope", "--scope 后缺少 <file>")
            );
            1
        }
        Route::OnlyResolveConflict => {
            eprintln!(
                "{}",
                tr!(
                    "--only-resolve and -c cannot be combined",
                    "--only-resolve 与 -c 不能同时使用"
                )
            );
            1
        }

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

/// `--scope` 的值不合法：打印统一报错并返回退出码。
fn invalid_scope(file: &str) -> i32 {
    eprintln!(
        "{}",
        trf!(
            "Invalid scope: {} (expected NAME or ., e.g. hello)",
            "无效作用域：{}（应为 NAME 或 .，例如 hello）",
            file
        )
    );
    1
}

/// 早退选项后面多写的词：报错并给出退出码，而不是静默忽略。
fn extra_args(extra: &[String], name: &str) -> Option<i32> {
    if extra.is_empty() {
        return None;
    }
    eprintln!("{}", trf!("{} takes no arguments", "{} 不接受参数", name));
    Some(1)
}
