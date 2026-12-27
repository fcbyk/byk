//! `cli.command` 对象的函数：命令行函数原样透传参数。

use super::params::{Param, Parsed};
use super::{COMMAND, help};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::net;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const CURL_PARAMS: &[Param] = &[Param::rest("args", "string[]")];

/// 打印 `command` 的相对目录；顶部统一说明“除 help 外都是命令行函数”。
pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(render().as_bytes())?;
    Ok(Outcome::Done)
}

fn render() -> String {
    let note = tr!(
        "Except help, every function takes raw command-line words (...args) and parses its own options\nUse --help to see the command-line arguments",
        "除 help 外，其余函数都接收原始命令行词（...args），自己解释选项\n使用 --help 选项查看命令行参数"
    );
    help::render_with_note(&COMMAND, note)
}

/// 命令行函数：参数原样转发给系统 curl，`-h`、`--help` 与退出码都透传。
///
/// 代理参数由 [`crate::net::curl`] 加在用户参数之前：curl 对重复的代理选项
/// 以最后一个为准，所以用户自己写的 `-x` / `--proxy` 自然覆盖。
pub(super) fn curl(parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    let status = net::curl()
        .args(parsed.rest())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn strip_ansi(text: &str) -> String {
        let mut output = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                output.push(c);
            }
        }
        output
    }

    #[test]
    fn help_rejects_arguments() {
        let error = crate::object::params::parse("cli.command.help", &[], &args(&["extra"]))
            .err()
            .unwrap();
        assert_eq!(error, "cli.command.help takes no arguments, got \"extra\"");
    }

    #[test]
    fn command_help_states_the_convention_once_and_lists_members() {
        let text = strip_ansi(&render());

        assert_eq!(
            text,
            "# Except help, every function takes raw command-line words (...args) and parses its own options\n# Use --help to see the command-line arguments\n\n# Print the current help\ncommand.help()\n\n# Run curl with byk's proxy settings\ncommand.curl(...args: string[])\n"
        );
    }

    #[test]
    fn curl_takes_rest_arguments_verbatim() {
        let parsed = crate::object::params::parse(
            "cli.command.curl",
            CURL_PARAMS,
            &args(&["--proxy=http://x", "-sSL", "https://example.com"]),
        )
        .unwrap();
        assert_eq!(
            parsed.rest(),
            &args(&["--proxy=http://x", "-sSL", "https://example.com"])
        );
    }
}
