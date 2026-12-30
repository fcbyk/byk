//! 组合根：把解析好的 [`Route`] 接到对应的页面或命令。

use crate::alias;
use crate::cli::{Cli, Route};
use crate::i18n::trf;
use crate::integrity;
use crate::model::PathLayout;
use crate::object;
use crate::outcome::{CommandResult, Outcome};
use crate::output;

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

        Route::UnknownOption { option } => {
            eprintln!("{}", trf!("Unknown option: {}", "未知选项：{}", option));
            1
        }

        // `cli.<object>...`：对象路由不碰别名查找，也不做别名完整性检查；
        // 只有 `cli.alias.run` 在执行前自行检查。
        Route::Object { segments, args } => finish(object::run(segments, args, layout)),

        Route::Alias { words } => {
            let base = layout.alias_dir();
            let check = integrity::check_dir(&base);
            if let Some(message) = integrity::report::route_block(&check, &base) {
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
