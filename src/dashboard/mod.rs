//! 无参数时的仪表盘：banner、域清单、别名清单。
//!
//! 与 `-h` 的固定文本分家：这里读配置、扫别名，内容随环境和目录变化。
//! 只打快照，不做任何刷新与交互，也不发网络请求——管道里跑同样安全。
//! 顶部的框在本模块的 [`banner`]，别名条目的渲染与 `byk <group>` 共用 [`crate::alias_list`]。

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

    if show_domains {
        for line in domain_lines(layout) {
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

/// 域清单：`work`、注册域、`special`，与 `-h` 的顺序一致，但只列名字。
///
/// `@` 是域名与文件名的分隔符，单独列域时不该出现。
fn domain_lines(layout: &PathLayout) -> Vec<String> {
    let mut names = vec!["work".to_string()];
    names.extend(layout.domains().iter().map(|domain| domain.name.clone()));
    names.push("special".to_string());

    render_domains(&names, display::get_terminal_width() as usize)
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
        let lines: Vec<String> = render_domains(&names(&["work", "alias", "special"]), 80)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(lines, vec!["Domains: [ work, alias, special ]"]);
    }

    #[test]
    fn domains_wrap_keep_comma_at_line_end() {
        let lines: Vec<String> = render_domains(
            &names(&["work", "alias", "proj", "client-a", "special"]),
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
                "  special",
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
}
