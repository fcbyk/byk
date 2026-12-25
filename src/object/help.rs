//! `cli.help` / `cli.completion.help`：按对象树的元数据渲染帮助目录。
//!
//! 参数写在括号里，带括号的是函数，不带括号的是对象；不写返回类型。

use colored::Colorize;

use super::{CLI, Node};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) fn run(args: &[String], _layout: &PathLayout) -> CommandResult {
    if let Some(extra) = args.first() {
        return Err(trf!(
            "help takes no arguments, got {:?}",
            "help 不接受参数，多出 {:?}",
            extra
        ));
    }
    write_stdout(render_cli().as_bytes())?;
    Ok(Outcome::Done)
}

/// `cli.help` 的输出：顶部先说明对象模式的调用约定，再接 `cli` 的直接成员。
fn render_cli() -> String {
    let intro = tr!(
        "Object mode: call functions without parentheses; pass arguments in order, separated by spaces\nNamed arguments (name = value) are not supported",
        "对象模式：调用函数无需括号，参数按顺序用空格分隔\n暂不支持命名参数（如 name=value）"
    );
    let mut output = String::new();
    for line in intro.lines() {
        output.push_str(&format!("{}\n", format!("# {line}").dimmed()));
    }
    output.push('\n');
    output.push_str(&render(&CLI));
    output
}

/// 渲染一个对象的直接成员：`#` 注释在上，调用签名在下，条目之间空一行。
/// 路径从对象自己的名字开始（`cli.help()`、`completion.help()`）。
pub(crate) fn render(object: &'static Node) -> String {
    let mut output = String::new();
    for node in object.children {
        if !output.is_empty() {
            output.push('\n');
        }
        for line in node.description.get().lines() {
            output.push_str(&format!("{}\n", format!("# {line}").dimmed()));
        }
        let path = format!("{}.{}", object.name, node.name);
        match &node.call {
            Some(callable) => {
                output.push_str(&format!("{path}({})\n", callable.params.get()));
            }
            None => output.push_str(&format!("{path}\n")),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::COMPLETION;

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
    fn cli_help_lists_functions_and_objects() {
        let text = strip_ansi(&render_cli());
        assert_eq!(
            text,
            "# Object mode: call functions without parentheses; pass arguments in order, separated by spaces\n# Named arguments (name = value) are not supported\n\n# Print this help\ncli.help()\n\n# Show or set the display language\n# With no argument, prints the current value\ncli.lang(code?: zh | en | auto)\n\n# Shell completion object; see cli.completion.help for its functions\ncli.completion\n"
        );
    }

    #[test]
    fn completion_help_lists_its_functions_relative_to_completion() {
        let text = strip_ansi(&render(&COMPLETION));
        assert_eq!(
            text,
            "# Print the current help\ncompletion.help()\n\n# Show the current completion status\ncompletion.status()\n\n# Install shell completion into the current shell's startup file\ncompletion.install()\n\n# Remove shell completion from the current shell's startup file\ncompletion.uninstall()\n\n# Print completion candidates for the generated scripts\n# Command function: takes raw command-line words and parses its own options\n# Use --help to see the command-line arguments\ncompletion.candidates(args: string[])\n\n# Print the registration script for a shell\ncompletion.script(shell: zsh | bash | fish | powershell | pwsh)\n"
        );
    }

    #[test]
    fn help_rejects_arguments() {
        let layout = crate::model::PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-help-test"),
            std::env::temp_dir().join("byk-object-help-alias"),
        );
        for args in [&["-h"][..], &["zh"][..]] {
            let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            assert!(run(&owned, &layout).is_err(), "{args:?}");
        }
    }
}
