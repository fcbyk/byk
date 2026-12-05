//! `byk` 与 `byk -h` 共用的那一页：banner、用法、选项、域清单、别名清单。
//!
//! 两个入口只差两处装饰：裸 `byk` 看设置（`ui.banner` / `ui.domains`），`-h` 一律全量，
//! 既不读设置也不打印设置的告警。内容本身相同，都要扫别名文件，所以这一页随目录与
//! 机器变化，不是常量。只打快照，不刷新、不发网络请求——管道里跑同样安全。
//! 顶部的框在本模块的 [`banner`]，别名条目的渲染与 `byk <group>` 共用 [`crate::alias_list`]。

mod banner;

use colored::Colorize;

use crate::alias_list;
use crate::filecmd::special::config::banner_enabled;
use crate::model::{DEFAULT_DOMAIN, MergedConfig, PathLayout, domain_description};
use crate::resolve;
use crate::utils::path::display_path;

const USAGE: &str = "byk [OPTIONS] [DOMAIN@NAME | ALIAS] [ARGS]...";

/// 这一页由谁调起。
pub(crate) enum Mode {
    /// 裸 `byk`：`ui.banner` / `ui.domains` 说了算。
    Dashboard,
    /// `-h`：永远完整，设置关不掉，也不读设置。
    Full,
}

pub fn run(layout: &PathLayout, mode: Mode) -> i32 {
    let (show_banner, show_domains) = match mode {
        Mode::Full => (true, true),
        Mode::Dashboard => (banner_enabled(layout), layout.config().domains_shown()),
    };

    for line in page(layout, show_banner, show_domains) {
        println!("{line}");
    }
    0
}

/// 整页的行；`run` 只负责打印。
fn page(layout: &PathLayout, show_banner: bool, show_domains: bool) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report(layout);
    let problems = loaded.report.problem_file_count();

    let mut lines = vec![String::new()];

    // 装饰可关，诊断不可关：有问题的文件数必须露出来。
    if show_banner || problems > 0 {
        lines.extend(banner::lines(problems));
        lines.push(String::new());
    }

    lines.push(format!("{} {}", "Usage:".green().bold(), USAGE));
    lines.push(String::new());
    lines.push("Options:".green().bold().to_string());
    lines.extend(table_lines(&option_rows()));
    lines.push(String::new());

    if show_domains {
        lines.push("Domains:".green().bold().to_string());
        lines.extend(table_lines(&domain_rows(layout)));
        lines.push(String::new());
    }

    lines.extend(alias_lines(&loaded.merged));
    lines.push(String::new());

    lines
}

fn option_rows() -> Vec<(String, String)> {
    [
        ("--version, -v", "Print version"),
        ("--help, -h", "Print help"),
        ("--paths", "Print CLI paths and file locations"),
        ("--check", "Check alias files for problems"),
    ]
    .into_iter()
    .map(|(label, desc)| (label.to_string(), desc.to_string()))
    .collect()
}

/// `Domains:` 的每一行：`work`、注册域、`special`，与寻址顺序一致。
///
/// 注册域写它的根目录，比一句抽象描述有用；默认域仍写那句话，除非根被改到了别处——
/// 那时再说 "under the CLI home" 就是在撒谎。
fn domain_rows(layout: &PathLayout) -> Vec<(String, String)> {
    let mut rows = vec![(label("work"), domain_description("work", false).to_string())];

    for domain in layout.domains().iter() {
        let description = if domain.name == DEFAULT_DOMAIN && !alias_root_moved(layout) {
            domain_description(DEFAULT_DOMAIN, true).to_string()
        } else {
            display_path(&domain.root)
        };
        rows.push((label(&domain.name), description));
    }

    rows.push((
        label("special"),
        domain_description("special", false).to_string(),
    ));
    rows
}

/// 域名后接 `@<name>`：`@` 是域名与文件名的分隔符，单独列域时也得带上。
fn label(name: &str) -> String {
    format!("{name}@<name>")
}

/// 默认域的根被改到别处才算覆盖：写回同一个值不该改变这一页。
fn alias_root_moved(layout: &PathLayout) -> bool {
    let default_root = layout.root_dir.join(DEFAULT_DOMAIN);
    layout.domains().root(DEFAULT_DOMAIN) != Some(default_root.as_path())
}

/// 两列表：标签按同段最宽的补齐，描述跟在后面。
///
/// 标签是 `名字@<name>`，域名只允许 ASCII，所以 `len()` 就是显示宽度。
fn table_lines(rows: &[(String, String)]) -> Vec<String> {
    let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);

    rows.iter()
        .map(|(label, desc)| {
            let padded = format!("{:width$}", label, width = width);
            format!("  {}  {}", padded.cyan().bold(), desc)
        })
        .collect()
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
    use std::path::Path;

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

    fn layout_at(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join(DEFAULT_DOMAIN))
    }

    /// 写一份设置文件，供 `from_dirs` 读入域表。
    fn write_config(root: &Path, document: &str) {
        std::fs::write(root.join("byk.config.json"), document).unwrap();
    }

    fn plain(lines: &[String]) -> Vec<String> {
        lines.iter().map(|line| strip_ansi(line)).collect()
    }

    fn position(lines: &[String], prefix: &str) -> usize {
        lines
            .iter()
            .position(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("no line starts with {prefix:?}"))
    }

    #[test]
    fn page_orders_usage_options_domains_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, true, true));

        assert!(position(&lines, "Usage:") < position(&lines, "Options:"));
        assert!(position(&lines, "Options:") < position(&lines, "Domains:"));
        assert!(position(&lines, "Domains:") < position(&lines, "Aliases"));
    }

    #[test]
    fn hidden_banner_starts_at_usage() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, false, true));

        assert_eq!(lines[0], "");
        assert!(lines[1].starts_with("Usage: byk"));
        assert!(!lines.iter().any(|line| line.starts_with("BYK v")));
    }

    #[test]
    fn hidden_domains_skip_the_block() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, false, false));

        assert!(!lines.iter().any(|line| line == "Domains:"));
        assert!(position(&lines, "Aliases") > position(&lines, "Options:"));
    }

    #[test]
    fn domain_rows_cover_the_builtins_in_address_order() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let labels: Vec<String> = domain_rows(&layout)
            .into_iter()
            .map(|(label, _)| label)
            .collect();

        assert_eq!(labels, ["work@<name>", "alias@<name>", "special@<name>"]);
    }

    #[test]
    fn registered_domains_show_their_path() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        std::fs::create_dir(&proj).unwrap();
        write_config(
            tmp.path(),
            &format!(
                r#"{{"domains": {{"proj": {{"path": "{}"}}}}}}"#,
                proj.display()
            ),
        );

        let layout = layout_at(tmp.path());
        let rows = domain_rows(&layout);

        assert_eq!(rows[1].0, "alias@<name>");
        assert_eq!(rows[1].1, "Alias files under the CLI home");
        assert_eq!(rows[2].0, "proj@<name>");
        assert_eq!(rows[2].1, display_path(&proj));
        assert_eq!(rows[3].0, "special@<name>");
    }

    #[test]
    fn moving_the_default_domain_switches_it_to_a_path() {
        let tmp = tempfile::tempdir().unwrap();
        let moved = tmp.path().join("dotfiles");
        std::fs::create_dir(&moved).unwrap();
        write_config(
            tmp.path(),
            &format!(
                r#"{{"domains": {{"alias": {{"path": "{}"}}}}}}"#,
                moved.display()
            ),
        );

        let layout = layout_at(tmp.path());
        let rows = domain_rows(&layout);

        assert_eq!(rows[1].0, "alias@<name>");
        assert_eq!(rows[1].1, display_path(&moved));
    }

    #[test]
    fn empty_aliases_collapse_to_one_line() {
        let merged: MergedConfig = std::collections::HashMap::new();
        assert_eq!(plain(&alias_lines(&merged)), vec!["Aliases: none"]);
    }

    #[test]
    fn table_lines_align_on_the_widest_label() {
        let rows = vec![
            ("work@<name>".to_string(), "Alias files".to_string()),
            ("special@<name>".to_string(), "Special files".to_string()),
        ];
        let lines = plain(&table_lines(&rows));

        assert_eq!(lines[0].find("Alias files"), lines[1].find("Special files"));
        assert!(lines[0].starts_with("  work@<name>"));
    }

    #[test]
    fn table_lines_keep_a_single_row_compact() {
        let rows = vec![("--cdn".to_string(), "Use CDN".to_string())];
        assert_eq!(plain(&table_lines(&rows)), vec!["  --cdn  Use CDN"]);
    }
}
