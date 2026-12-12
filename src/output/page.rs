//! `byk` 的三页输出：整页帮助、`--scope` 用法、直接执行分组时的子别名清单。
//!
//! 裸 `byk` 与 `-h` 输出一字不差。内容随目录与机器变化，都要扫别名文件，
//! 所以这一页不是常量。只打快照，不刷新、不发网络请求——管道里跑同样安全。
//! 顶部的框在本模块的 [`super::banner`]，条目渲染与 `byk <group>` 共用 [`super::list`]。
//! 域清单不在这里：域只是 `--scope` 的取值，跟着那个选项一起出现。

use colored::Colorize;

use super::banner;
use super::list;
use super::table;
use crate::model::{DEFAULT_DOMAIN, MergedConfig, PathLayout, domain_description};
use crate::resolve;
use crate::utils::display;
use crate::utils::path::display_path;

const USAGE: &str = "byk [OPTIONS] [COMMAND | ALIAS [SUB_ALIAS]...] [ARGS]...";

pub fn run(layout: &PathLayout, commands: &[(&str, &str)]) -> i32 {
    for line in page(layout, commands) {
        println!("{line}");
    }
    0
}

/// 整页的行；`run` 只负责打印。
fn page(layout: &PathLayout, commands: &[(&str, &str)]) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report(layout);
    let problems = loaded.report.problem_file_count();

    let mut lines = vec![String::new()];
    lines.extend(banner::lines(problems));
    lines.push(String::new());

    let options = option_rows();
    let label_width = options
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    let terminal_width = display::get_terminal_width() as usize;

    lines.extend(table::usage_lines(USAGE, terminal_width));
    lines.push(String::new());
    lines.push("Options:".green().bold().to_string());
    lines.extend(table::two_column(&options, label_width, terminal_width));
    lines.push(String::new());

    lines.extend(command_lines(&loaded.merged, commands));
    lines.push(String::new());

    lines
}

/// `byk --scope` 没跟文件：这个选项的用法，加上它能取的值。
///
/// 域清单只在这里出现：`-h` 里没有它，域已经只是 `--scope` 的取值。
pub(crate) fn render_scope_usage(layout: &PathLayout) -> i32 {
    for line in scope_page(layout) {
        println!("{line}");
    }
    1
}

fn scope_page(layout: &PathLayout) -> Vec<String> {
    let domains = domain_rows(layout);
    let label_width = domains
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    let terminal_width = display::get_terminal_width() as usize;

    let mut lines = vec![String::new()];
    lines.extend(table::usage_lines(
        "byk --scope <DOMAIN@NAME> [ALIAS [SUB_ALIAS]...] [ARGS]...",
        terminal_width,
    ));
    lines.push(String::new());
    lines.push("Domains:".green().bold().to_string());
    lines.extend(table::two_column(&domains, label_width, terminal_width));
    lines.push(String::new());
    lines.push("Aliases come from that file only; without --scope, from the merged space.".into());
    lines.push(String::new());

    lines
}

/// `byk -c` 没跟命令名：这个选项的用法，加上内置命令表。
///
/// 与 `--scope` 那页同构，但没给名字不是错误——这一页是来找「有什么」的，退出码 0。
/// 命令表由调用方传进来，output 不认识 builtin。
pub(crate) fn render_command_usage(commands: &[(&str, &str)]) -> i32 {
    for line in command_page(commands) {
        println!("{line}");
    }
    0
}

fn command_page(commands: &[(&str, &str)]) -> Vec<String> {
    let rows: Vec<(String, String)> = commands
        .iter()
        .map(|(name, description)| (name.to_string(), description.to_string()))
        .collect();
    let label_width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    let terminal_width = display::get_terminal_width() as usize;

    let mut lines = vec![String::new()];
    lines.extend(table::usage_lines(
        "byk -c [COMMAND [ARGS]...]",
        terminal_width,
    ));
    lines.push(String::new());
    lines.push("Commands:".green().bold().to_string());
    lines.extend(table::two_column(&rows, label_width, terminal_width));
    lines.push(String::new());
    lines.push("Each command explains its own arguments: byk -c <COMMAND> -h".into());
    lines.push(String::new());

    lines
}

fn option_rows() -> Vec<(String, String)> {
    [
        ("--version, -V", "Print version"),
        ("--help, -h", "Print help"),
        ("--scope <DOMAIN@NAME>", "Run aliases from one file only"),
        ("--command, -c <BUILTIN>", "Run a builtin command"),
    ]
    .into_iter()
    .map(|(label, desc)| (label.to_string(), desc.to_string()))
    .collect()
}

/// `Domains:` 的每一行：`work` 与注册域，与寻址顺序一致。
///
/// 注册域写它的根目录，比一句抽象描述有用；默认域仍写那句话，除非根被改到了别处——
/// 那时再说 "under the CLI home" 就是在撒谎。不参与合并的注册域标 `(file-scoped)`，
/// 解释下面为什么要按文件寻址才能拿到它的别名；`work` / `alias` 天生合并，不用标。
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

/// `-h` 的别名段最多列这么多条；超出时指向 `print alias`，那一页才是全量清单。
const HELP_ALIAS_LIMIT: usize = 20;

/// 命令与别名同表：内置命令排在别名之前路由，同名的别名被遮蔽，所以两行不能分家。
///
/// 内置命令永远存在，空态只在别名与命令都为空时出现——那时收成一行，不留空块。
fn command_lines(merged: &MergedConfig, commands: &[(&str, &str)]) -> Vec<String> {
    let (items, truncated) = list::render_lines_with_limit(merged, commands, HELP_ALIAS_LIMIT);

    if items.is_empty() {
        return vec![format!(
            "{} {}",
            "Command or Aliases:".green().bold(),
            "none".dimmed()
        )];
    }

    let mut lines = vec!["Command or Aliases:".green().bold().to_string()];
    lines.extend(items);
    if truncated {
        lines.push(format!(
            "  {}  {}",
            "...".dimmed(),
            "run `byk print alias` to see all aliases".dimmed()
        ));
    }
    lines
}

/// `byk <group>` 的页面：直接执行分组时列出它的子别名。
///
/// 与整页共用同一套条目渲染，标题换成 `Usage:` + 分组路径。子清单不截断——一个分组
/// 几十条时没有第二个入口能看全。
pub(crate) fn render_group(path: &str, children: &MergedConfig) {
    let lines = list::render_lines(children);

    println!();
    let usage = format!("byk {} [SUB_ALIAS] [ARGS]...", path);
    for line in table::usage_lines(&usage, display::get_terminal_width() as usize) {
        println!("{line}");
    }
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

    const TEST_COMMANDS: &[(&str, &str)] = &[
        ("file", "edit byk's files"),
        ("print", "print what byk knows"),
    ];

    fn position(lines: &[String], prefix: &str) -> usize {
        lines
            .iter()
            .position(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("no line starts with {prefix:?}"))
    }

    #[test]
    fn page_orders_usage_options_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, TEST_COMMANDS));

        assert!(position(&lines, "Usage:") < position(&lines, "Options:"));
        assert!(position(&lines, "Options:") < position(&lines, "Command or Aliases:"));
        // 域清单搬到了 `--scope` 那一页，帮助页里不该再出现
        assert!(!lines.iter().any(|line| line.starts_with("Domains:")));
    }

    #[test]
    fn scope_page_lists_the_domains_it_accepts() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&scope_page(&layout));

        assert!(lines[1].starts_with("Usage: byk --scope <DOMAIN@NAME>"));
        assert!(position(&lines, "Domains:") > 1);
        assert!(lines.iter().any(|line| line.starts_with("  work@<name>")));
        assert!(lines.iter().any(|line| line.starts_with("  alias@<name>")));
    }

    #[test]
    fn command_page_lists_every_builtin_even_when_it_is_off() {
        // 这页回答「有哪些、怎么打开」，不按设置过滤：`add` / `remove` 关着也要出现
        const TEST_BUILTINS: &[(&str, &str)] = &[
            ("add", "add an alias from a tap or a script"),
            ("file", "edit byk's files"),
            ("print", "print what byk knows"),
            ("remove", "remove an alias that add installed"),
        ];
        let lines = plain(&command_page(TEST_BUILTINS));

        assert_eq!(lines[0], "");
        assert!(lines[1].starts_with("Usage: byk -c [COMMAND [ARGS]...]"));
        assert!(position(&lines, "Commands:") > 1);
        for name in ["add", "file", "print", "remove"] {
            assert!(
                lines
                    .iter()
                    .any(|line| line.starts_with(&format!("  {name} ")))
            );
        }
    }

    #[test]
    fn page_starts_with_the_banner() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page(&layout, TEST_COMMANDS));

        assert_eq!(lines[0], "");
        assert!(lines[2].starts_with("BYK v"));
        assert!(lines.iter().any(|line| line.starts_with("Usage: byk")));
    }

    #[test]
    fn domain_rows_cover_the_builtins_in_address_order() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let labels: Vec<String> = domain_rows(&layout)
            .into_iter()
            .map(|(label, _)| label)
            .collect();

        assert_eq!(labels, ["work@<name>", "alias@<name>"]);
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
                // 正斜杠才是落盘形态：Windows 反斜杠会在 JSON 里被当成转义符
                display_path(&proj)
            ),
        );

        let layout = layout_at(tmp.path());
        let rows = domain_rows(&layout);

        assert_eq!(rows[1].0, "alias@<name>");
        assert_eq!(rows[1].1, "Alias files under the CLI home");
        assert_eq!(rows[2].0, "proj@<name>");
        assert_eq!(rows[2].1, format!("{} (file-scoped)", display_path(&proj)));
        assert_eq!(rows.len(), 3);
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
                display_path(&moved)
            ),
        );

        let layout = layout_at(tmp.path());
        let rows = domain_rows(&layout);

        assert_eq!(rows[1].0, "alias@<name>");
        assert_eq!(rows[1].1, display_path(&moved));
    }

    #[test]
    fn the_command_list_never_empties_out() {
        // 内置命令永远在，别名一条都没有时也轮不到 `none` 那行
        let merged: MergedConfig = std::collections::HashMap::new();
        assert_eq!(
            plain(&command_lines(&merged, TEST_COMMANDS)),
            vec![
                "Command or Aliases:",
                "  file   edit byk's files #cmd",
                "  print  print what byk knows #cmd",
            ]
        );
    }

    #[test]
    fn table_lines_align_on_the_widest_label() {
        let rows = vec![
            ("work@<name>".to_string(), "Alias files".to_string()),
            (
                "alias@<name>".to_string(),
                "Alias files under the CLI home".to_string(),
            ),
        ];
        let lines = plain(&table::two_column(&rows, 14, 80));

        assert_eq!(
            lines[0].find("Alias files"),
            lines[1].find("Alias files under")
        );
        assert!(lines[0].starts_with("  work@<name>"));
    }

    #[test]
    fn table_lines_keep_a_single_row_compact() {
        let rows = vec![("--cdn".to_string(), "Use CDN".to_string())];
        assert_eq!(
            plain(&table::two_column(&rows, 5, 80)),
            vec!["  --cdn  Use CDN"]
        );
    }

    #[test]
    fn table_lines_wrap_under_the_description_column() {
        let rows = vec![(
            "proj@<name>".to_string(),
            "/home/u/projects/account-book".to_string(),
        )];

        let lines = plain(&table::two_column(&rows, 11, 30));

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
        let lines = plain(&page(&layout, TEST_COMMANDS));

        let column = |needle: &str| {
            lines
                .iter()
                .find(|line| line.contains(needle))
                .and_then(|line| line.find(needle))
                .unwrap()
        };
        assert_eq!(
            column("Print version"),
            column("Run aliases from one file only")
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
    fn command_lines_show_everything() {
        let merged = merged_with(&["aaa", "bbb", "ccc"]);

        let lines = plain(&command_lines(&merged, TEST_COMMANDS));

        // 标题 + 两条内置命令 + 三条别名
        assert_eq!(lines.len(), 6);
        assert!(!lines.iter().any(|line| line.contains("more (byk")));
    }

    #[test]
    fn more_than_twenty_aliases_are_capped_with_a_pointer() {
        let names: Vec<String> = (0..21).map(|index| format!("a{index:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let merged = merged_with(&refs);

        let lines = plain(&command_lines(&merged, TEST_COMMANDS));

        // 标题 + 两条内置命令 + 20 条别名 + 提示行
        assert_eq!(lines.len(), 24);
        assert!(lines.iter().any(|line| line.contains("a19")));
        assert!(!lines.iter().any(|line| line.contains("a20")));
        assert!(
            lines
                .last()
                .unwrap()
                .contains("run `byk print alias` to see all aliases")
        );
    }

    #[test]
    fn exactly_twenty_aliases_are_not_capped() {
        let names: Vec<String> = (0..20).map(|index| format!("a{index:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let merged = merged_with(&refs);

        let lines = plain(&command_lines(&merged, TEST_COMMANDS));

        // 标题 + 两条内置命令 + 20 条别名
        assert_eq!(lines.len(), 23);
        assert!(!lines.iter().any(|line| line.contains("byk print alias")));
    }

    #[test]
    fn builtin_commands_sort_in_with_aliases() {
        let merged = merged_with(&["sprout"]);

        // 名字列宽由所有行一起决定：两条命令对一条别名
        assert_eq!(
            plain(&command_lines(&merged, TEST_COMMANDS)),
            vec![
                "Command or Aliases:",
                "  file    edit byk's files #cmd",
                "  print   print what byk knows #cmd",
                "  sprout  echo hi",
            ]
        );
    }

    #[test]
    fn a_builtin_shadows_the_alias_of_the_same_name() {
        let merged = merged_with(&["file"]);

        let lines = plain(&command_lines(&merged, TEST_COMMANDS));

        assert_eq!(lines.iter().filter(|line| line.contains("file")).count(), 1);
        assert!(
            lines
                .iter()
                .any(|line| line.ends_with("edit byk's files #cmd"))
        );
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
                display_path(&loose),
                display_path(&joined)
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
