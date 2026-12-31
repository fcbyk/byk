//! `byk` 的两页输出：整页帮助、直接执行分组时的子别名清单。
//!
//! 裸 `byk` 与 `-h` 输出一字不差。内容随目录与机器变化，都要扫别名文件，
//! 所以这一页不是常量。只打快照，不刷新、不发网络请求——管道里跑同样安全。
//! 顶部的框在本模块的 [`super::banner`]，条目渲染与 `byk <group>` 共用 [`super::list`]。

use colored::Colorize;

use super::banner;
use super::list;
use super::table;
use crate::i18n::{Text, tr, trf};
use crate::model::{MergedConfig, PathLayout};
use crate::resolve;
use crate::utils::display;

const USAGE: Text = Text::new(
    "byk [OPTIONS] [ALIAS] [SUB_ALIAS]... [ARGS]...",
    "byk [选项] [别名] [子别名]... [参数]...",
);

/// `.help` 索引页的用法：把三种形态与 `.help` 自己一起列全。
const HELP_USAGE: Text = Text::new(
    "byk [OPTIONS] [ALIAS] [SUB_ALIAS]... [ARGS]...\nbyk <DOMAIN@NAME> [ALIAS] [SUB_ALIAS]... [ARGS]...\nbyk .<COMMAND> [ARGS]...\nbyk .help [TOPIC]",
    "byk [选项] [别名] [子别名]... [参数]...\nbyk <DOMAIN@NAME> [别名] [子别名]... [参数]...\nbyk .<命令> [参数]...\nbyk .help [主题]",
);

pub fn run(layout: &PathLayout) -> i32 {
    for line in page(layout) {
        println!("{line}");
    }
    0
}

/// 整页的行；`run` 只负责打印。
fn page(layout: &PathLayout) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report(layout);
    page_with(layout, &loaded)
}

/// 指定工作目录的整页输出，供测试隔离当前目录里的别名文件。
#[cfg(test)]
fn page_at(layout: &PathLayout, cwd: &std::path::Path) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report_at(layout, cwd);
    page_with(layout, &loaded)
}

fn page_with(layout: &PathLayout, loaded: &resolve::LoadedAliases) -> Vec<String> {
    let problems = loaded.report.problem_file_count();

    let mut lines = vec![String::new()];
    lines.extend(banner::lines(problems));
    lines.push(String::new());
    lines.push(crate::integrity::report::hash_line(layout));
    lines.push(String::new());

    let options = option_rows();
    let label_width = options
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    let terminal_width = display::get_terminal_width() as usize;

    lines.extend(table::usage_lines(USAGE.get(), terminal_width));
    lines.push(String::new());
    lines.push(tr!("Options:", "选项:").green().bold().to_string());
    lines.extend(table::two_column(&options, label_width, terminal_width));

    let aliases = alias_lines(&loaded.merged);
    if !aliases.is_empty() {
        lines.push(String::new());
        lines.extend(aliases);
    }
    lines.push(String::new());
    lines.push(
        tr!(
            "More help: byk .help <command | concept>",
            "更多帮助：byk .help <命令 | 概念>"
        )
        .dimmed()
        .to_string(),
    );
    lines.push(String::new());

    lines
}

/// `byk .help`（或 `byk .`）：帮助主题索引——完整用法、内置命令与概念。
///
/// 这一页是来找「有什么」的，退出码 0。命令与概念表由调用方传进来，
/// output 不认识 builtin。
pub(crate) fn render_help_index(commands: &[(&str, &str)], concepts: &[(&str, &str)]) -> i32 {
    for line in help_page(commands, concepts) {
        println!("{line}");
    }
    0
}

fn help_page(commands: &[(&str, &str)], concepts: &[(&str, &str)]) -> Vec<String> {
    let terminal_width = display::get_terminal_width() as usize;

    let mut lines = vec![String::new()];
    lines.extend(table::usage_lines(HELP_USAGE.get(), terminal_width));
    lines.push(String::new());
    // 清单只列主题名：用法行已经带了点，再写一遍会被误读成 `byk ..check`
    lines.push(tr!("Commands:", "命令:").green().bold().to_string());
    lines.extend(section_rows(commands, terminal_width));
    lines.push(String::new());
    lines.push(tr!("Concepts:", "概念:").green().bold().to_string());
    lines.extend(section_rows(concepts, terminal_width));
    lines.push(String::new());
    lines.push(
        tr!(
            "Show a topic: byk .help <command | concept>",
            "查看某个主题：byk .help <命令 | 概念>"
        )
        .into(),
    );
    lines.push(String::new());

    lines
}

/// 一节的 `名字 + 说明` 两列表；列宽按这一节自己的最长名字算。
fn section_rows(entries: &[(&str, &str)], terminal_width: usize) -> Vec<String> {
    let rows: Vec<(String, String)> = entries
        .iter()
        .map(|(name, description)| (name.to_string(), description.to_string()))
        .collect();
    let label_width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    table::two_column(&rows, label_width, terminal_width)
}

fn option_rows() -> Vec<(String, String)> {
    [
        ("--version, -V", tr!("Print version", "打印版本")),
        ("--help, -h", tr!("Print help", "打印帮助")),
    ]
    .into_iter()
    .map(|(label, desc)| (label.to_string(), desc.to_string()))
    .collect()
}

/// `-h` 的别名段最多列这么多条；超出时指向 `list`，那一页才是全量清单。
const HELP_ALIAS_LIMIT: usize = 20;

/// 别名段：这一页只有合并空间，内置命令不在其中——它们归 `byk .help`。
///
/// 空态整段不出：没有别名时连标题都不打，页面只剩 banner、用法与选项三块。
fn alias_lines(merged: &MergedConfig) -> Vec<String> {
    let (items, truncated) = list::render_lines_with_limit(merged, HELP_ALIAS_LIMIT);

    if items.is_empty() {
        return Vec::new();
    }

    let mut lines = vec![tr!("Aliases:", "别名:").green().bold().to_string()];
    lines.extend(items);
    if truncated {
        lines.push(format!(
            "  {}  {}",
            "...".dimmed(),
            tr!(
                "run `byk .list` to see all aliases",
                "运行 `byk .list` 查看全部别名"
            )
            .dimmed()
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
    let usage = trf!(
        "byk {} [SUB_ALIAS]... [ARGS]...",
        "byk {} [子别名]... [参数]...",
        path
    );
    for line in table::usage_lines(&usage, display::get_terminal_width() as usize) {
        println!("{line}");
    }
    if !lines.is_empty() {
        println!();
        println!("{}", tr!("Sub Aliases:", "子别名:").green().bold());
        for line in &lines {
            println!("{}", line);
        }
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DEFAULT_DOMAIN;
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
    fn page_orders_usage_options_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        std::fs::create_dir_all(layout.alias_dir()).unwrap();
        std::fs::write(
            layout.alias_dir().join("demo.byk.json"),
            r#"{"hello": "echo hi"}"#,
        )
        .unwrap();

        let lines = plain(&page_at(&layout, tmp.path()));

        assert!(position(&lines, "Usage:") < position(&lines, "Options:"));
        assert!(position(&lines, "Options:") < position(&lines, "Aliases:"));
        assert!(position(&lines, "Aliases:") < position(&lines, "More help:"));
        assert!(!lines.iter().any(|line| line.starts_with("Domains:")));
    }

    #[test]
    fn a_page_without_aliases_stops_after_the_options() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());

        let lines = plain(&page_at(&layout, tmp.path()));

        assert!(!lines.iter().any(|line| line.starts_with("Aliases:")));
        assert!(
            lines
                .iter()
                .any(|line| line.contains("More help: byk .help"))
        );
        // 末尾仍留一个空行：提示符不贴着最后一行
        assert_eq!(lines.last().unwrap(), "");
    }

    #[test]
    fn help_page_lists_commands_and_concepts() {
        const TEST_BUILTINS: &[(&str, &str)] = &[
            ("completion", "manage shell completion"),
            ("help", "show help topics"),
        ];
        const TEST_CONCEPTS: &[(&str, &str)] = &[("domain", "domains and addresses")];
        let lines = plain(&help_page(TEST_BUILTINS, TEST_CONCEPTS));

        assert_eq!(lines[0], "");
        assert!(lines[1].starts_with("Usage: byk [OPTIONS] [ALIAS] [SUB_ALIAS]... [ARGS]..."));
        assert!(lines[2].starts_with("       byk <DOMAIN@NAME>"));
        assert!(lines[3].starts_with("       byk .<COMMAND> [ARGS]..."));
        assert!(lines[4].starts_with("       byk .help [TOPIC]"));
        assert!(position(&lines, "Commands:") > 1);
        assert!(position(&lines, "Concepts:") > position(&lines, "Commands:"));
        for name in ["completion", "help"] {
            assert!(
                lines
                    .iter()
                    .any(|line| line.starts_with(&format!("  {name} ")))
            );
        }
        assert!(lines.iter().any(|line| line.starts_with("  domain ")));
        assert!(
            lines
                .iter()
                .any(|line| line.contains("byk .help <command | concept>"))
        );
    }

    #[test]
    fn page_starts_with_the_banner() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page_at(&layout, tmp.path()));

        assert_eq!(lines[0], "");
        assert!(lines[2].starts_with("BYK v"));
        assert!(lines.iter().any(|line| line.starts_with("Usage: byk")));
    }

    #[test]
    fn an_empty_space_drops_the_whole_block() {
        // 内置命令不在这页，所以空态真的会出现
        let merged: MergedConfig = std::collections::HashMap::new();
        assert!(alias_lines(&merged).is_empty());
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
        let lines = plain(&page_at(&layout, tmp.path()));

        let column = |needle: &str| {
            lines
                .iter()
                .find(|line| line.contains(needle))
                .and_then(|line| line.find(needle))
                .unwrap()
        };
        assert_eq!(column("Print version"), column("Print help"));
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

        let lines = plain(&alias_lines(&merged));

        // 标题 + 三条别名
        assert_eq!(lines.len(), 4);
        assert!(!lines.iter().any(|line| line.contains("more (byk")));
    }

    #[test]
    fn more_than_twenty_aliases_are_capped_with_a_pointer() {
        let names: Vec<String> = (0..21).map(|index| format!("a{index:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let merged = merged_with(&refs);

        let lines = plain(&alias_lines(&merged));

        // 标题 + 20 条别名 + 提示行
        assert_eq!(lines.len(), 22);
        assert!(lines.iter().any(|line| line.contains("a19")));
        assert!(!lines.iter().any(|line| line.contains("a20")));
        assert!(
            lines
                .last()
                .unwrap()
                .contains("run `byk .list` to see all aliases")
        );
    }

    #[test]
    fn exactly_twenty_aliases_are_not_capped() {
        let names: Vec<String> = (0..20).map(|index| format!("a{index:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let merged = merged_with(&refs);

        let lines = plain(&alias_lines(&merged));

        // 标题 + 20 条别名
        assert_eq!(lines.len(), 21);
        assert!(!lines.iter().any(|line| line.contains("byk .list")));
    }

    #[test]
    fn a_builtin_name_is_just_an_alias_name_now() {
        // 名字不再被内置命令占住：叫 `file` 的别名照常列出来
        let merged = merged_with(&["file", "sprout"]);

        assert_eq!(
            plain(&alias_lines(&merged)),
            vec!["Aliases:", "  file    echo hi", "  sprout  echo hi"]
        );
    }
}
