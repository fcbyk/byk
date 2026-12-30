//! `cli.help` / `cli.completion.help`：按对象树的元数据渲染帮助目录。
//!
//! 参数写在括号里，带括号的是函数，不带括号的是对象；不写返回类型。

use super::params::{Param, Parsed};
use super::{CLI, Node};
use crate::i18n::tr;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) fn run(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(render_cli().as_bytes())?;
    Ok(Outcome::Done)
}

/// VS Code 默认暗色主题的 TS 高亮色。
const PROPERTY: (u8, u8, u8) = (0x9c, 0xdc, 0xfe);
const FUNCTION: (u8, u8, u8) = (0xc5, 0x86, 0xc0);
const TYPE: (u8, u8, u8) = (0x4e, 0xc9, 0xb0);

fn paint(text: &str, (r, g, b): (u8, u8, u8)) -> String {
    if colored::control::SHOULD_COLORIZE.should_colorize() {
        format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn dim(text: &str) -> String {
    if colored::control::SHOULD_COLORIZE.should_colorize() {
        format!("\x1b[2m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

/// `cli.help` 的输出：顶部先说明对象模式的调用约定，再接 `cli` 的直接成员。
fn render_cli() -> String {
    let intro = tr!(
        "Object mode: call functions without parentheses; pass arguments in order, separated by spaces\nNamed arguments: name=value (functions with rest parameters are positional only)\nMost objects have a help function; call it to see the object's help\nTop-level objects: alias (same as cli.alias), ref (same as alias.ref)",
        "对象模式：调用函数无需括号，参数按顺序用空格分隔\n支持命名参数：name=value；带剩余参数的函数只按位置传值\n大多数对象都有 help 函数，调用它查看该对象的帮助\n顶层对象：alias（与 cli.alias 相同）、ref（与 alias.ref 相同）"
    );
    render_with_note(&CLI, intro)
}

/// 对象级说明（`#` 注释，整行 dimmed）+ 空行 + 直接成员列表；`cli.help` 与
/// `command.help` 共用。
pub(crate) fn render_with_note(object: &'static Node, note: &str) -> String {
    let mut output = String::new();
    for line in note.lines() {
        output.push_str(&format!("{}\n", dim(&format!("# {line}"))));
    }
    output.push('\n');
    output.push_str(&render(object));
    output
}

/// 渲染一个对象的直接成员：`#` 注释在上，调用签名在下，条目之间空一行。
/// 路径从对象自己的名字开始（`cli.help()`、`completion.help()`）。
/// 属性（含根对象前缀）浅蓝，函数名紫色，类型与枚举青绿，标点保持默认色。
pub(crate) fn render(object: &'static Node) -> String {
    let mut output = String::new();
    for node in object.children {
        if !output.is_empty() {
            output.push('\n');
        }
        for line in node.description.get().lines() {
            output.push_str(&format!("{}\n", dim(&format!("# {line}"))));
        }
        let prefix = paint(&format!("{}.", object.name), PROPERTY);
        match &node.call {
            Some(callable) => {
                output.push_str(&format!(
                    "{prefix}{}{}\n",
                    paint(node.name, FUNCTION),
                    render_params(callable.params)
                ));
            }
            None => {
                output.push_str(&format!("{prefix}{}\n", paint(node.name, PROPERTY)));
            }
        }
    }
    output
}

/// 别名文件对象的帮助：顶部一行说明 + 静态命令签名列表。
///
/// 不读文件状态也不显示路径；要看路径用 `ref.<name>.path`。
pub(crate) fn render_file_object(object_path: &str) -> String {
    let intro = tr!(
        "Commands for this alias file; same as the subcommands of alias.file",
        "这个别名文件的命令；与 alias.file 的子命令相同"
    );
    let mut output = format!("{}\n", dim(&format!("# {intro}")));
    for name in crate::object::ref_file::command_names() {
        let params = if name == "help" {
            "()".to_string()
        } else {
            render_params(&[Param::rest("args", "string[]")])
        };
        output.push_str(&format!(
            "{}{}{}\n",
            paint(&format!("{object_path}."), PROPERTY),
            paint(name, FUNCTION),
            params
        ));
    }
    output
}

fn render_params(params: &[Param]) -> String {
    let parts: Vec<String> = params.iter().map(render_one_param).collect();
    format!("({})", render_param_list(&parts.join(", ")))
}

fn render_one_param(param: &Param) -> String {
    if param.rest {
        format!("...{}: {}", param.name, param.ty)
    } else if let Some(default) = param.default {
        format!("{}: {} = {}", param.name, param.ty, default)
    } else if param.optional {
        format!("{}?: {}", param.name, param.ty)
    } else {
        format!("{}: {}", param.name, param.ty)
    }
}

fn render_param_list(params: &str) -> String {
    let mut output = String::new();
    let mut chars = params.chars().peekable();
    let mut in_type = false;

    while let Some(&c) = chars.peek() {
        if c == ',' {
            chars.next();
            in_type = false;
            output.push(',');
        } else if c == ':' {
            chars.next();
            in_type = true;
            output.push(':');
        } else if c == '?' {
            chars.next();
            output.push('?');
        } else if c.is_whitespace() {
            chars.next();
            output.push(c);
        } else if c.is_alphanumeric() || c == '_' {
            let mut ident = String::new();
            while let Some(&next) = chars.peek() {
                if next.is_alphanumeric() || next == '_' {
                    ident.push(next);
                    chars.next();
                } else {
                    break;
                }
            }
            if in_type {
                output.push_str(&paint(&ident, TYPE));
            } else {
                output.push_str(&paint(&ident, PROPERTY));
            }
        } else {
            chars.next();
            output.push(c);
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
            "# Object mode: call functions without parentheses; pass arguments in order, separated by spaces\n# Named arguments: name=value (functions with rest parameters are positional only)\n# Most objects have a help function; call it to see the object's help\n# Top-level objects: alias (same as cli.alias), ref (same as alias.ref)\n\n# Print this help\ncli.help()\n\n# Run the CLI with the given arguments; same as byk <args>\ncli.main(...args: string[])\n\n# Show or set the display language\n# With no argument, prints the current value\ncli.lang(code?: zh | en | auto)\n\n# Print paths of CLI-related directories and files\ncli.paths(format: text | json = text)\n\n# Shell completion object\ncli.completion\n\n# Agent skill object (byk-use)\ncli.skill\n\n# Command-line command wrappers\ncli.command\n\n# Network proxy settings\ncli.proxy\n\n# Integrity hash lock object (defaults to the alias base directory)\ncli.hash\n\n# Manage aliases\ncli.alias\n"
        );
    }

    #[test]
    fn completion_help_lists_its_functions_relative_to_completion() {
        let text = strip_ansi(&render(&COMPLETION));
        assert_eq!(
            text,
            "# Print the current help\ncompletion.help()\n\n# Show the current completion status\ncompletion.status()\n\n# Install shell completion into the current shell's startup file\ncompletion.install()\n\n# Remove shell completion from the current shell's startup file\ncompletion.uninstall()\n\n# Print completion candidates for the generated scripts\n# Use --help to see the command-line arguments\ncompletion.candidates(...args: string[])\n\n# Print the registration script for a shell\ncompletion.script(shell: zsh | bash | fish | powershell | pwsh)\n"
        );
    }

    #[test]
    fn file_object_help_is_a_static_signature_list() {
        let text = strip_ansi(&render_file_object("ref.ops"));
        assert_eq!(
            text,
            "# Commands for this alias file; same as the subcommands of alias.file\nref.ops.init(...args: string[])\nref.ops.destroy(...args: string[])\nref.ops.clear(...args: string[])\nref.ops.set(...args: string[])\nref.ops.remove(...args: string[])\nref.ops.json(...args: string[])\nref.ops.path(...args: string[])\nref.ops.rename(...args: string[])\nref.ops.clone(...args: string[])\nref.ops.merge(...args: string[])\nref.ops.link(...args: string[])\nref.ops.help()\n"
        );
    }

    #[test]
    fn help_rejects_arguments() {
        for args in [&["-h"][..], &["zh"][..]] {
            let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            let error = crate::object::params::parse("cli.help", &[], &owned).err();
            assert_eq!(
                error,
                Some(format!("cli.help takes no arguments, got {:?}", args[0]))
            );
        }
    }
}
