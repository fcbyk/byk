//! `byk` 与 `byk -h` 共用的那一页：banner、用法、选项、域清单、别名清单。
//!
//! 两个入口只差三处：裸 `byk` 看设置（`ui.banner` / `ui.domains`）、别名清单全列；
//! `-h` 一律全量、不读设置，别名清单只取前 [`ALIAS_ROWS`] 条并提示去 `byk` 看全。
//! 内容本身相同，都要扫别名文件，所以这一页随目录与机器变化，不是常量。只打快照，
//! 不刷新、不发网络请求——管道里跑同样安全。
//! 顶部的框在本模块的 [`banner`]，别名条目的渲染与 `byk <group>` 共用 [`crate::alias_list`]。

mod banner;

use colored::Colorize;

use crate::alias_list;
use crate::filecmd::special::config::banner_enabled;
use crate::model::{DEFAULT_DOMAIN, MergedConfig, PathLayout, domain_description};
use crate::resolve;
use crate::utils::display;
use crate::utils::path::display_path;

const USAGE: &str = "byk [OPTIONS] [DOMAIN@NAME | ALIAS] [ARGS]...";

/// `-h` 里最多列几条别名：再多就把页面撑成一份清单，用法参考反而找不到。
///
/// `byk` 不截——它就是「我有什么」，出口在它身上。
const ALIAS_ROWS: usize = 20;

/// 这一页由谁调起。
pub(crate) enum Mode {
    /// 裸 `byk`：`ui.banner` / `ui.domains` 说了算，别名全列。
    Dashboard,
    /// `-h`：装饰关不掉，别名清单截断。
    Full,
}

pub fn run(layout: &PathLayout, mode: Mode) -> i32 {
    let (show_banner, show_domains, alias_limit) = match mode {
        Mode::Full => (true, true, Some(ALIAS_ROWS)),
        Mode::Dashboard => (
            banner_enabled(layout),
            layout.config().domains_shown(),
            None,
        ),
    };

    for line in page(layout, show_banner, show_domains, alias_limit) {
        println!("{line}");
    }
    0
}

/// 描述至少留这么宽：终端窄到放不下标签时宁可溢出，也不逐字折行。
const MIN_TEXT_WIDTH: usize = 20;

/// 整页的行；`run` 只负责打印。`alias_limit` 为 `None` 时别名全列。
fn page(
    layout: &PathLayout,
    show_banner: bool,
    show_domains: bool,
    alias_limit: Option<usize>,
) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report(layout);
    let problems = loaded.report.problem_file_count();

    let mut lines = vec![String::new()];

    // 装饰可关，诊断不可关：有问题的文件数必须露出来。
    if show_banner || problems > 0 {
        lines.extend(banner::lines(problems));
        lines.push(String::new());
    }

    let options = option_rows();
    let domains = if show_domains {
        domain_rows(layout)
    } else {
        Vec::new()
    };
    // 两张表共用一列：同一页里描述不该错开。
    let label_width = options
        .iter()
        .chain(domains.iter())
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    let terminal_width = display::get_terminal_width() as usize;

    lines.push(format!("{} {}", "Usage:".green().bold(), USAGE));
    lines.push(String::new());
    lines.push("Options:".green().bold().to_string());
    lines.extend(table_lines(&options, label_width, terminal_width));
    lines.push(String::new());

    if show_domains {
        lines.push("Domains:".green().bold().to_string());
        lines.extend(table_lines(&domains, label_width, terminal_width));
        lines.push(String::new());
    }

    lines.extend(alias_lines(&loaded.merged, alias_limit));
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
/// 那时再说 "under the CLI home" 就是在撒谎。不参与合并的注册域标 `(file-scoped)`，
/// 解释下面 `Aliases:` 里为什么没有它的别名；`work` / `alias` 天生合并，`special` 没有
/// 文件目录，谁都不用标。
fn domain_rows(layout: &PathLayout) -> Vec<(String, String)> {
    let mut rows = vec![(label("work"), domain_description("work", false).to_string())];

    for domain in layout.domains().iter() {
        let mut description = if domain.name == DEFAULT_DOMAIN && !alias_root_moved(layout) {
            domain_description(DEFAULT_DOMAIN, true).to_string()
        } else {
            display_path(&domain.root)
        };
        if !domain.merge {
            description.push_str(" (file-scoped)");
        }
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

/// 两列表：标签按 `label_width` 补齐，描述超宽折到描述列对齐的续行。
///
/// 标签是 `名字@<name>`，域名只允许 ASCII，所以 `len()` 就是显示宽度；描述里可能有
/// 一整条路径，单个词也会比剩余宽度长，交给 [`display::wrap_to_width`] 硬折。
fn table_lines(
    rows: &[(String, String)],
    label_width: usize,
    terminal_width: usize,
) -> Vec<String> {
    let column = 2 + label_width + 2;
    let available = terminal_width.saturating_sub(column).max(MIN_TEXT_WIDTH);
    let indent = " ".repeat(column);

    let mut lines = Vec::new();
    for (label, desc) in rows {
        let padded = format!("{:width$}", label, width = label_width);
        let mut wrapped = display::wrap_to_width(desc, available).into_iter();
        let first = wrapped.next().unwrap_or_default();
        lines.push(format!("  {}  {}", padded.cyan().bold(), first));
        for rest in wrapped {
            lines.push(format!("{indent}{rest}"));
        }
    }
    lines
}

/// 别名清单；一条都没有时收成 `Aliases: none` 一行，不留空块。
///
/// 截断时补一行去处的提示——`byk` 不截，所以那句话永远成立。
fn alias_lines(merged: &MergedConfig, limit: Option<usize>) -> Vec<String> {
    let (items, hidden) = match limit {
        Some(limit) => alias_list::render_lines_limited(merged, limit),
        None => (alias_list::render_lines(merged), 0),
    };

    if items.is_empty() && hidden == 0 {
        return vec![format!("{} {}", "Aliases:".green().bold(), "none".dimmed())];
    }

    let mut lines = vec!["Aliases:".green().bold().to_string()];
    lines.extend(items);
    if hidden > 0 {
        lines.push(format!(
            "  {}",
            format!("... {hidden} more (byk lists them all)").dimmed()
        ));
    }
    lines
}

/// `byk <group>` 的页面：直接执行分组时列出它的子别名。
///
/// 与整页共用同一套条目渲染，标题换成 `Usage:` + 分组路径。子清单不截断——一个分组
/// 几十条时没有第二个入口能看全。
pub(crate) fn render_group(path: &str, children: &MergedConfig) {
    let lines = alias_list::render_lines(children);

    println!();
    println!(
        "{} byk {} [SUB_ALIAS] [ARGS]...",
        "Usage:".green().bold(),
        path
    );
    if !lines.is_empty() {
        println!();
        println!("{}", "Sub Aliases:".green().bold());
        for line in &lines {
            println!("{}", line);
        }
    }
    println!();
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
        let lines = plain(&page(&layout, true, true, None));

        assert!(position(&lines, "Usage:") < position(&lines, "Options:"));
        assert!(position(&lines, "Options:") < position(&lines, "Domains:"));
        assert!(position(&lines, "Domains:") < position(&lines, "Aliases"));
    }

    #[test]
    fn hidden_banner_starts_at_usage() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, false, true, None));

        assert_eq!(lines[0], "");
        assert!(lines[1].starts_with("Usage: byk"));
        assert!(!lines.iter().any(|line| line.starts_with("BYK v")));
    }

    #[test]
    fn hidden_domains_skip_the_block() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, false, false, None));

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
        assert_eq!(rows[2].1, format!("{} (file-scoped)", display_path(&proj)));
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
        assert_eq!(plain(&alias_lines(&merged, None)), vec!["Aliases: none"]);
    }

    #[test]
    fn table_lines_align_on_the_widest_label() {
        let rows = vec![
            ("work@<name>".to_string(), "Alias files".to_string()),
            ("special@<name>".to_string(), "Special files".to_string()),
        ];
        let lines = plain(&table_lines(&rows, 14, 80));

        assert_eq!(lines[0].find("Alias files"), lines[1].find("Special files"));
        assert!(lines[0].starts_with("  work@<name>"));
    }

    #[test]
    fn table_lines_keep_a_single_row_compact() {
        let rows = vec![("--cdn".to_string(), "Use CDN".to_string())];
        assert_eq!(plain(&table_lines(&rows, 5, 80)), vec!["  --cdn  Use CDN"]);
    }

    #[test]
    fn table_lines_wrap_under_the_description_column() {
        let rows = vec![(
            "proj@<name>".to_string(),
            "/home/u/projects/account-book".to_string(),
        )];

        let lines = plain(&table_lines(&rows, 11, 30));

        let head = "  proj@<name>  ";
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with(head));
        // 续行从描述列开始，不是行首
        assert!(lines[1].starts_with(&" ".repeat(head.len())));
        // 折行只挪位置，不丢字符
        assert_eq!(
            format!("{}{}", &lines[0][head.len()..], lines[1].trim_start()),
            "/home/u/projects/account-book"
        );
    }

    #[test]
    fn one_page_uses_one_description_column() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, false, true, None));

        assert_eq!(
            lines
                .iter()
                .find(|line| line.contains("Print version"))
                .map(|line| line.find("Print version"))
                .unwrap(),
            lines
                .iter()
                .find(|line| line.contains("Alias files in the current directory"))
                .map(|line| line.find("Alias files"))
                .unwrap(),
        );
    }

    /// 造一份只含顶层叶子的合并空间，供别名段的测试用。
    fn merged_with(names: &[&str]) -> MergedConfig {
        use crate::model::{AliasValue, MergedNode, ResolvedAlias};
        use crate::resolve::to_alias_definition;

        let mut merged = MergedConfig::new();
        for name in names {
            merged.insert(
                (*name).to_string(),
                MergedNode {
                    alias: Some(ResolvedAlias {
                        definition: to_alias_definition(&AliasValue::Str("echo hi".into())),
                        source: "alias@test".into(),
                        source_path: None,
                        paths: Vec::new(),
                    }),
                    ..Default::default()
                },
            );
        }
        merged
    }

    #[test]
    fn a_limited_alias_list_points_at_byk() {
        let merged = merged_with(&["aaa", "bbb", "ccc"]);

        let lines = plain(&alias_lines(&merged, Some(2)));

        assert_eq!(
            lines,
            vec![
                "Aliases:",
                "  aaa  echo hi",
                "  bbb  echo hi",
                "  ... 1 more (byk lists them all)",
            ]
        );
    }

    #[test]
    fn an_unlimited_alias_list_shows_everything() {
        let merged = merged_with(&["aaa", "bbb", "ccc"]);

        let lines = plain(&alias_lines(&merged, None));

        assert_eq!(lines.len(), 4);
        assert!(!lines.iter().any(|line| line.contains("more (byk")));
    }

    #[test]
    fn domains_outside_the_merged_space_are_marked() {
        let tmp = tempfile::tempdir().unwrap();
        let loose = tmp.path().join("loose");
        let joined = tmp.path().join("joined");
        std::fs::create_dir(&loose).unwrap();
        std::fs::create_dir(&joined).unwrap();
        write_config(
            tmp.path(),
            &format!(
                r#"{{"domains": {{"loose": "{}", "joined": {{"path": "{}", "merge": true}}}}}}"#,
                loose.display(),
                joined.display()
            ),
        );

        let layout = layout_at(tmp.path());
        let rows = domain_rows(&layout);

        let row = |name: &str| {
            rows.iter()
                .find(|(label, _)| label == &format!("{name}@<name>"))
                .map(|(_, desc)| desc.clone())
                .unwrap()
        };
        assert!(row("loose").ends_with("(file-scoped)"), "{}", row("loose"));
        assert!(!row("joined").contains("file-scoped"));
        assert!(!row("alias").contains("file-scoped"));
    }
}
