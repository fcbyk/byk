//! 首页：无参数时的用法、banner、域清单与别名清单。
//!
//! 这是唯一的帮助页——`-h` 不再是特殊 token，用法在这里读。
//! 内容随环境与目录变化：读配置、扫别名，只打快照，不刷新、不发网络请求，
//! 管道里跑同样安全。顶部的框在本模块的 [`banner`]，条目渲染与 `byk <group>`
//! 共用 [`crate::alias_list`]。

mod banner;

use colored::Colorize;

use crate::alias_list;
use crate::filecmd::special::config::banner_enabled;
use crate::model::{MergedConfig, PathLayout};
use crate::resolve;
use crate::utils::display;

/// 区块内容的缩进：域折行与别名条目同一个值。
const INDENT: usize = 2;

pub fn run(layout: &PathLayout) -> i32 {
    let loaded = resolve::load_merged_aliases_report(layout);
    let problems = loaded.report.problem_file_count();
    let show_banner = banner_enabled(layout);
    let show_domains = layout.config().domains_shown();

    println!();

    // 装饰可关，诊断不可关：有问题的文件数必须露出来。
    if show_banner || problems > 0 {
        banner::render(problems);
        println!();
    }

    let width = display::get_terminal_width() as usize;
    for line in usage_lines(width) {
        println!("{line}");
    }
    println!();

    if show_domains {
        for line in domain_lines(layout, width) {
            println!("{line}");
        }
        println!();
    }
    for line in alias_lines(&loaded.merged) {
        println!("{line}");
    }
    println!();

    0
}

/// 三种寻址形式，一行一个空间：第一个 token 决定去哪，后面的词归那个空间。
///
/// 只有别名词带 `...`——它是这一页唯一需要说明「可以多个」的地方；
/// `[args]` 是复数，括号本身已经说明可选。
fn usage_lines(width: usize) -> Vec<String> {
    let rows: Vec<(String, String)> = [
        (
            "byk <alias>... [args]",
            "Run an alias from the merged space",
        ),
        (
            "byk <domain>@<file> <alias>... [args]",
            "Run an alias from one file",
        ),
        ("byk - <command> [args]", "Run a built-in command"),
    ]
    .into_iter()
    .map(|(form, desc)| (form.to_string(), desc.to_string()))
    .collect();

    let mut lines = vec!["Usage:".green().bold().to_string()];
    lines.extend(display::two_column_lines(&rows, width));
    lines
}

/// 域清单：`work` 与注册域，与补全的顺序一致，但只列名字。
///
/// `@` 是域名与文件名的分隔符，单独列域时不该出现。
fn domain_lines(layout: &PathLayout, width: usize) -> Vec<String> {
    let mut names = vec!["work".to_string()];
    names.extend(layout.domains().iter().map(|domain| domain.name.clone()));

    render_domains(&names, width)
}

/// 放得下就一行，放不下折成括号块：内容行缩进，逗号留在行尾，`]` 独占一行。
///
/// 宽度按无颜色的文本算，颜色只加在标签上。
fn render_domains(names: &[String], width: usize) -> Vec<String> {
    let joined = names.join(", ");
    let single_plain = format!("Domains: [ {joined} ]");
    if display::get_display_width(&single_plain) <= width {
        return vec![format!("{} [ {joined} ]", domain_label())];
    }

    let mut lines = vec![format!("{} [", domain_label())];
    let mut current = String::new();

    for (index, name) in names.iter().enumerate() {
        // 只在中间项后面加逗号，末项不加。
        let token = if index + 1 == names.len() {
            name.clone()
        } else {
            format!("{name},")
        };

        if current.is_empty() {
            current = format!("{}{token}", " ".repeat(INDENT));
            continue;
        }

        let candidate = format!("{current} {token}");
        if display::get_display_width(&candidate) > width {
            lines.push(current);
            current = format!("{}{token}", " ".repeat(INDENT));
        } else {
            current = candidate;
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }
    lines.push("]".to_string());
    lines
}

fn domain_label() -> String {
    "Domains:".green().bold().to_string()
}

/// 别名清单；一条都没有时收成 `Aliases: none` 一行，不留空块。
fn alias_lines(merged: &MergedConfig) -> Vec<String> {
    let items = alias_list::render_lines(merged);
    if items.is_empty() {
        return vec![format!("{} {}", "Aliases:".green().bold(), "none".dimmed())];
    }

    let mut lines = vec!["Aliases:".green().bold().to_string()];
    lines.extend(items);
    lines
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

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn domains_fit_on_one_line() {
        let lines: Vec<String> = render_domains(&names(&["work", "alias"]), 80)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(lines, vec!["Domains: [ work, alias ]"]);
    }

    #[test]
    fn domains_wrap_keep_comma_at_line_end() {
        let lines: Vec<String> = render_domains(
            &names(&["work", "alias", "proj", "client-a", "client-b"]),
            30,
        )
        .iter()
        .map(|line| strip_ansi(line))
        .collect();
        assert_eq!(
            lines,
            vec![
                "Domains: [",
                "  work, alias, proj, client-a,",
                "  client-b",
                "]",
            ]
        );
    }

    #[test]
    fn domains_never_split_a_name() {
        let lines: Vec<String> = render_domains(&names(&["work", "公司内网"]), 10)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(lines, vec!["Domains: [", "  work,", "  公司内网", "]"]);
    }

    #[test]
    fn empty_aliases_collapse_to_one_line() {
        let merged: MergedConfig = std::collections::HashMap::new();
        let plain: Vec<String> = alias_lines(&merged)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(plain, vec!["Aliases: none"]);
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
}
