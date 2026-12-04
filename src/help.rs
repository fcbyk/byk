//! `byk - help`：用法、内置命令、域与别名的总帮助。
//!
//! 与仪表盘分工：这里回答「怎么用」，恒显 banner，不受 `ui.banner` /
//! `ui.domains` 影响，也不显示诊断；域与别名只列前几条，其余指向
//! `- dashboard`——两个页面才各自有边界。

use colored::Colorize;

use crate::alias_list;
use crate::banner;
use crate::model::{Command, PathLayout, domain_description};
use crate::resolve;
use crate::utils::display;
use crate::utils::path::display_path;

/// 域清单最多几行（`work` 与默认域占前两行）。
const DOMAIN_LIMIT: usize = 5;

/// 别名清单最多几行。
const ALIAS_LIMIT: usize = 10;

pub fn run(layout: &PathLayout) -> i32 {
    let width = display::get_terminal_width() as usize;
    let merged = resolve::load_merged(layout);

    println!();
    // 帮助页是参照物：不看 `ui.banner`，也不显示诊断。
    banner::render(0);
    println!();

    for line in usage_lines(width) {
        println!("{line}");
    }
    println!();

    for line in command_lines(width) {
        println!("{line}");
    }
    println!();

    let (rows, hidden) = domain_rows(layout);
    println!("{}", "Domains:".green().bold());
    for line in display::two_column_lines(&rows, width) {
        println!("{line}");
    }
    if hidden > 0 {
        println!("{}", more_hint(hidden));
    }
    println!();

    let (aliases, hidden) = alias_list::render_lines_limited(&merged, ALIAS_LIMIT);
    if aliases.is_empty() {
        println!("{} {}", "Aliases:".green().bold(), "none".dimmed());
    } else {
        println!("{}", "Aliases:".green().bold());
        for line in &aliases {
            println!("{line}");
        }
        if hidden > 0 {
            println!("{}", more_hint(hidden));
        }
    }
    println!();

    0
}

/// 三种寻址形式，一行一个空间：第一个 token 决定去哪，后面的词归那个空间。
///
/// 只有别名词带 `...`——它是这一页唯一需要说明「可以多个」的地方；
/// `[args]` 是复数，括号本身已经说明可选。
fn usage_lines(width: usize) -> Vec<String> {
    let rows = rows_of(&[
        (
            "byk <alias>... [args]",
            "Run an alias from the merged space",
        ),
        (
            "byk <domain>@<file> <alias>... [args]",
            "Run an alias from one file",
        ),
        ("byk - <command> [args]", "Run a built-in command"),
    ]);

    let mut lines = vec!["Usage:".green().bold().to_string()];
    lines.extend(display::two_column_lines(&rows, width));
    lines
}

/// 内置命令清单；名字、顺序与说明都来自 [`Command`]，不另写一份。
fn command_lines(width: usize) -> Vec<String> {
    let rows: Vec<(String, String)> = Command::ALL
        .iter()
        .map(|command| {
            (
                command.name().to_string(),
                command.description().to_string(),
            )
        })
        .collect();

    let mut lines = vec!["Commands:".green().bold().to_string()];
    lines.extend(display::two_column_lines(&rows, width));
    lines
}

/// 域清单：`work` 与默认域给说明，其余注册域给配置的根目录。
///
/// 返回前 [`DOMAIN_LIMIT`] 行与未显示的行数——超出部分指向仪表盘。
fn domain_rows(layout: &PathLayout) -> (Vec<(String, String)>, usize) {
    let default = layout.domains().default_name();
    let mut rows: Vec<(String, String)> = vec![(
        "work".to_string(),
        domain_description("work", false).to_string(),
    )];
    rows.extend(layout.domains().iter().map(|domain| {
        let description = if domain.name == default {
            domain_description(&domain.name, true).to_string()
        } else {
            display_path(&domain.root)
        };
        (domain.name.clone(), description)
    }));

    let hidden = rows.len().saturating_sub(DOMAIN_LIMIT);
    rows.truncate(DOMAIN_LIMIT);
    (rows, hidden)
}

fn more_hint(hidden: usize) -> String {
    format!("  … {} more; run `byk - dashboard`", hidden)
        .dimmed()
        .to_string()
}

fn rows_of(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(label, desc)| (label.to_string(), desc.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next();
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    #[test]
    fn usage_lists_the_three_spaces() {
        let plain: Vec<String> = usage_lines(80)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(
            plain,
            vec![
                "Usage:",
                "  byk <alias>... [args]                  Run an alias from the merged space",
                "  byk <domain>@<file> <alias>... [args]  Run an alias from one file",
                "  byk - <command> [args]                 Run a built-in command",
            ]
        );
    }

    #[test]
    fn usage_stacks_when_the_terminal_is_narrow() {
        let plain: Vec<String> = usage_lines(50)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(
            plain,
            vec![
                "Usage:",
                "  byk <alias>... [args]",
                "    Run an alias from the merged space",
                "  byk <domain>@<file> <alias>... [args]",
                "    Run an alias from one file",
                "  byk - <command> [args]",
                "    Run a built-in command",
            ]
        );
    }

    #[test]
    fn commands_cover_every_builtin() {
        let plain: Vec<String> = command_lines(80)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(plain.len(), Command::ALL.len() + 1);
        assert_eq!(plain[0], "Commands:");
        assert_eq!(
            plain.last().unwrap(),
            "  dashboard  Show what you can run here"
        );
    }
}
