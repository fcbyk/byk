//! `cli.command` 对象的函数：命令行函数原样透传参数，旧 `-c curl` 行为不变。

use super::{COMMAND, help};
use crate::builtin::curl as imp;
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

/// 打印 `command` 的相对目录；顶部统一说明“除 help 外都是命令行函数”。
pub(super) fn help(args: &[String], _layout: &PathLayout) -> CommandResult {
    if let Some(extra) = args.first() {
        return Err(trf!(
            "`command.help` takes no arguments, got {:?}",
            "`command.help` 不接受参数，多出 {:?}",
            extra
        ));
    }
    write_stdout(render().as_bytes())?;
    Ok(Outcome::Done)
}

fn render() -> String {
    let note = tr!(
        "Except help, every function is a command-line function: takes raw command-line words and parses its own options\nUse --help to see the command-line arguments",
        "除 help 外，其余函数都是命令行函数：接收原始命令行词，自己解释选项\n使用 --help 选项查看命令行参数"
    );
    help::render_with_note(&COMMAND, note)
}

/// 命令行函数：参数原样转发给 `builtin::curl`，`-h`、`--help` 与退出码都透传。
pub(super) fn curl(args: &[String], _layout: &PathLayout) -> CommandResult {
    imp::run(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-command-test"),
            std::env::temp_dir().join("byk-object-command-alias"),
        )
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
        let error = help(&args(&["extra"]), &layout()).err().unwrap();
        assert_eq!(error, "`command.help` takes no arguments, got \"extra\"");
    }

    #[test]
    fn command_help_states_the_convention_once_and_lists_members() {
        let text = strip_ansi(&render());

        assert_eq!(
            text,
            "# Except help, every function is a command-line function: takes raw command-line words and parses its own options\n# Use --help to see the command-line arguments\n\n# Print the current help\ncommand.help()\n\n# Run curl with byk's proxy settings\ncommand.curl(args: string[])\n"
        );
    }
}
