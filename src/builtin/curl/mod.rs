//! `byk -c curl`：系统 curl 的薄封装，自动套用 byk 的代理选择。
//!
//! 代理参数由 [`crate::net::curl`] 加在用户参数之前：curl 对重复的代理选项
//! 以最后一个为准，所以用户自己写的 `-x` / `--proxy` 自然覆盖。其余参数、
//! `-h` 与退出码都原样透传。

use crate::i18n::trf;
use crate::net;
use crate::outcome::{CommandResult, Outcome};

pub(crate) fn describe(_candidate: &str) -> Option<&'static str> {
    None
}

pub(crate) fn complete(_args: &[String], _partial: &str) -> Vec<String> {
    Vec::new()
}

pub(crate) fn run(args: &[String]) -> CommandResult {
    let status = net::curl()
        .args(args)
        .status()
        .map_err(|error| trf!("Failed to run curl: {}", "运行 curl 失败：{}", error))?;
    match status.code() {
        Some(code) => Ok(Outcome::from_code(code)),
        None => Ok(Outcome::Exit(signal_exit_code(&status))),
    }
}

#[cfg(unix)]
fn signal_exit_code(status: &std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status.signal().map_or(1, |signal| 128 + signal)
}

#[cfg(not(unix))]
fn signal_exit_code(_status: &std::process::ExitStatus) -> i32 {
    1
}
