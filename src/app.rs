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
            None => output::page::run(layout, &builtin::all()),
        },
        Route::Version { extra } => match extra_args(extra, "version") {
            Some(code) => code,
            None => output::version::run(),
        },

        // `--scope` 换掉查找的根：给了 tap 或路径就只查它，没给就报缺少参数。
        Route::MissingScope | Route::OnlyResolveMissingScopeFile => {
            eprintln!(
                "{}",
                tr!(
                    "missing <TAP | PATH> after --scope",
                    "--scope 后缺少 <TAP | 路径>"
                )
            );
            1
        }
        Route::Scope { file, args } => match resolve::resolve_scope_arg(layout, file) {
            Ok(_) => finish(alias::run_scoped(file, args, layout)),
            Err(message) => {
                eprintln!("{message}");
                1
            }
        },

        // `--only-resolve`：只解析并打印 JSON，不执行；可与 `--scope` 搭配。
        Route::OnlyResolve { scope, words } => {
            let scope = match scope {
                Some(file) => match resolve::resolve_scope_arg(layout, file) {
                    Ok(_) => Some(file.as_str()),
                    Err(message) => {
                        eprintln!("{message}");
                        return 1;
                    }
                },
                None => None,
            };
            finish(alias::run_only_resolve(scope, words, layout))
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

        // `--list`：列出合并空间里的别名；可带一个可选计数。
        Route::List { words } => finish(output::list::run(words, layout).map(|()| Outcome::Done)),
        Route::ListConflict => {
            eprintln!(
                "{}",
                tr!(
                    "--list and -c cannot be combined",
                    "--list 与 -c 不能同时使用"
                )
            );
            1
        }
        Route::ListScopeConflict => {
            eprintln!(
                "{}",
                tr!(
                    "--list and --scope cannot be combined",
                    "--list 与 --scope 不能同时使用"
                )
            );
            1
        }

        // `-c` 是内置命令的唯一入口，必须跟命令名；名字不命中由 `builtin` 拒绝。
        Route::MissingCommand => {
            eprintln!("{}", tr!("missing <COMMAND> after -c", "-c 后缺少 <命令>"));
            1
        }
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

/// 早退选项后面多写的词：报错并给出退出码，而不是静默忽略。
fn extra_args(extra: &[String], name: &str) -> Option<i32> {
    if extra.is_empty() {
        return None;
    }
    eprintln!("{}", trf!("{} takes no arguments", "{} 不接受参数", name));
    Some(1)
}
