//! `cli.help`：按对象树的元数据渲染帮助目录。

use colored::Colorize;

use super::{CLI, Node};
use crate::i18n::trf;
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
    write_stdout(render(&CLI).as_bytes())?;
    Ok(Outcome::Done)
}

/// 渲染一个对象下的全部可调用属性：`#` 注释在上，调用签名在下，条目之间空一行。
pub(crate) fn render(object: &'static Node) -> String {
    let mut output = String::new();
    let mut path = vec![object.name.to_string()];
    render_children(object.children, &mut path, &mut output);
    output
}

fn render_children(
    children: &'static [&'static Node],
    path: &mut Vec<String>,
    output: &mut String,
) {
    for node in children {
        if let Some(callable) = &node.call {
            if !output.is_empty() {
                output.push('\n');
            }
            for line in node.description.get().lines() {
                output.push_str(&format!("{}\n", format!("# {line}").dimmed()));
            }
            let usage = callable.usage.get();
            if usage.is_empty() {
                output.push_str(&format!("{}.{}\n", path.join("."), node.name));
            } else {
                output.push_str(&format!("{}.{} {}\n", path.join("."), node.name, usage));
            }
        }
        if !node.children.is_empty() {
            path.push(node.name.to_string());
            render_children(node.children, path, output);
            path.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn help_lists_methods_from_the_tree() {
        let text = strip_ansi(&render(&CLI));
        assert_eq!(
            text,
            "# Print this help\ncli.help\n\n# Show or set the display language\n# With no argument, prints the current value\ncli.lang <code?: zh | en | auto>\n"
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
