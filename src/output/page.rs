//! `byk` 的三页输出：整页帮助、`--scope` 用法、直接执行分组时的子别名清单。
//!
//! 裸 `byk` 与 `-h` 输出一字不差。内容随目录与机器变化，都要扫别名文件，
//! 所以这一页不是常量。只打快照，不刷新、不发网络请求——管道里跑同样安全。
//! 顶部的框在本模块的 [`super::banner`]，条目渲染与 `byk <group>` 共用 [`super::list`]。
//! 文件清单不在这里：文件只是 `--scope` 的取值，跟着那个选项一起出现。

use colored::Colorize;

use super::banner;
use super::list;
use super::table;
use crate::i18n::{Text, tr, trf};
use crate::model::{MergedConfig, PathLayout};
use crate::resolve;
use crate::utils::display;

const USAGE: Text = Text::new(
    "byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]...",
    "byk [选项] [别名 [子别名]...] [参数]...",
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
    page_with(&loaded)
}

/// 指定工作目录的整页输出，供测试隔离当前目录里的别名文件。
#[cfg(test)]
fn page_at(layout: &PathLayout, cwd: &std::path::Path) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report_at(layout, cwd);
    page_with(&loaded)
}

fn page_with(loaded: &resolve::LoadedAliases) -> Vec<String> {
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

    lines
}

/// `byk --scope` 没跟文件：这个选项的用法，加上它能取的值。
///
/// 文件清单只在这里出现：`-h` 里没有它，文件已经只是 `--scope` 的取值。
pub(crate) fn render_scope_usage() -> i32 {
    for line in scope_page() {
        println!("{line}");
    }
    1
}

fn scope_page() -> Vec<String> {
    let files = path_rows();
    let label_width = files
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    let terminal_width = display::get_terminal_width() as usize;

    let mut lines = vec![String::new()];
    lines.extend(table::usage_lines(
        tr!(
            "byk --scope <PATH> [ALIAS [SUB_ALIAS]...] [ARGS]...",
            "byk --scope <路径> [别名 [子别名]...] [参数]..."
        ),
        terminal_width,
    ));
    lines.push(String::new());
    lines.push(tr!("Paths:", "路径:").green().bold().to_string());
    lines.extend(table::two_column(&files, label_width, terminal_width));
    lines.push(String::new());
    lines.push(
        tr!(
            "`<PATH>` omits the `.byk.json` suffix; directories use their anonymous `.byk.json`.",
            "`<路径>` 无需写 `.byk.json` 后缀；目录取其下的匿名 `.byk.json`。"
        )
        .into(),
    );
    lines.push(
        tr!(
            "Aliases come from that file only; without --scope, from the merged space.",
            "别名只来自该文件；不带 --scope 时来自合并空间。"
        )
        .into(),
    );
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
        tr!("byk -c [COMMAND] [ARGS]...", "byk -c [命令] [参数]..."),
        terminal_width,
    ));
    lines.push(String::new());
    lines.push(tr!("Commands:", "命令:").green().bold().to_string());
    lines.extend(table::two_column(&rows, label_width, terminal_width));
    lines.push(String::new());
    lines.push(
        tr!(
            "Each command explains its own arguments: byk -c <COMMAND> -h",
            "每个命令自行说明参数：byk -c <命令> -h"
        )
        .into(),
    );
    lines.push(String::new());

    lines
}

fn option_rows() -> Vec<(String, String)> {
    [
        ("--version, -V", tr!("Print version", "打印版本")),
        ("--help, -h", tr!("Print help", "打印帮助")),
        (
            "--scope <PATH>",
            tr!("Run aliases from one file only", "只在一个文件里运行别名"),
        ),
        (
            "--only-resolve",
            tr!(
                "Print an alias's resolved JSON without running it",
                "把别名解析成 JSON 而不执行"
            ),
        ),
        ("-c <COMMAND>", tr!("Run a builtin command", "运行内置命令")),
    ]
    .into_iter()
    .map(|(label, desc)| (label.to_string(), desc.to_string()))
    .collect()
}

/// `Paths:` 的每一行：命名文件、当前目录匿名文件、目录下的匿名文件与绝对路径。
fn path_rows() -> Vec<(String, String)> {
    vec![
        (
            "<name>".to_string(),
            tr!(
                "`<name>.byk.json` in the current directory",
                "当前目录下的 `<name>.byk.json`"
            )
            .to_string(),
        ),
        (
            ".".to_string(),
            tr!(
                "The anonymous `.byk.json` in the current directory",
                "当前目录下的匿名 `.byk.json`"
            )
            .to_string(),
        ),
        (
            "<dir>/".to_string(),
            tr!(
                "The anonymous `.byk.json` inside the `<dir>` directory",
                "`<dir>` 目录下的匿名 `.byk.json`"
            )
            .to_string(),
        ),
        (
            "/abs/path/<name>".to_string(),
            tr!(
                "`<name>.byk.json` at an absolute path",
                "绝对路径下的 `<name>.byk.json`"
            )
            .to_string(),
        ),
    ]
}

/// `-h` 的别名段最多列这么多条；超出时指向 `list`，那一页才是全量清单。
const HELP_ALIAS_LIMIT: usize = 20;

/// 别名段：这一页只有合并空间，内置命令不在其中——它们归 `byk -c`。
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
                "run `byk -c list` to see all aliases",
                "运行 `byk -c list` 查看全部别名"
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
        "byk {} [SUB_ALIAS] [ARGS]...",
        "byk {} [子别名] [参数]...",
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
        PathLayout::from_dirs(root.to_path_buf(), root.to_path_buf())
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
        std::fs::write(tmp.path().join("demo.byk.json"), r#"{"hello": "echo hi"}"#).unwrap();

        let lines = plain(&page_at(&layout, tmp.path()));

        assert!(position(&lines, "Usage:") < position(&lines, "Options:"));
        assert!(position(&lines, "Options:") < position(&lines, "Aliases:"));
        // 文件清单搬到了 `--scope` 那一页，帮助页里不该再出现
        assert!(!lines.iter().any(|line| line.starts_with("Files:")));
    }

    #[test]
    fn a_page_without_aliases_stops_after_the_options() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());

        let lines = plain(&page_at(&layout, tmp.path()));

        assert!(!lines.iter().any(|line| line.starts_with("Aliases:")));
        assert!(lines[lines.len() - 2].contains("Run a builtin command"));
        // 末尾仍留一个空行：提示符不贴着最后一条选项
        assert_eq!(lines.last().unwrap(), "");
    }

    #[test]
    fn scope_page_lists_the_paths_it_accepts() {
        let lines = plain(&scope_page());

        assert!(lines[1].starts_with("Usage: byk --scope <PATH>"));
        assert!(position(&lines, "Paths:") > 1);
        assert!(lines.iter().any(|line| line.starts_with("  <name>")));
        assert!(lines.iter().any(|line| line.starts_with("  .  ")));
        assert!(lines.iter().any(|line| line.starts_with("  <dir>/")));
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("  /abs/path/<name>"))
        );
    }

    #[test]
    fn command_page_lists_every_builtin() {
        const TEST_BUILTINS: &[(&str, &str)] = &[
            ("completion", "manage shell completion"),
            ("list", "list aliases in the merge space"),
            ("print", "print what byk knows"),
        ];
        let lines = plain(&command_page(TEST_BUILTINS));

        assert_eq!(lines[0], "");
        assert!(lines[1].starts_with("Usage: byk -c [COMMAND] [ARGS]..."));
        assert!(position(&lines, "Commands:") > 1);
        for name in ["completion", "list", "print"] {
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
        let lines = plain(&page_at(&layout, tmp.path()));

        assert_eq!(lines[0], "");
        assert!(lines[2].starts_with("BYK v"));
        assert!(lines.iter().any(|line| line.starts_with("Usage: byk")));
    }

    #[test]
    fn path_rows_list_named_anonymous_directory_and_absolute_paths() {
        let rows = path_rows();
        let labels: Vec<String> = rows.iter().map(|(label, _)| label.clone()).collect();

        assert_eq!(labels, ["<name>", ".", "<dir>/", "/abs/path/<name>"]);
        assert_eq!(rows[0].1, "`<name>.byk.json` in the current directory");
        assert_eq!(
            rows[1].1,
            "The anonymous `.byk.json` in the current directory"
        );
        assert_eq!(
            rows[2].1,
            "The anonymous `.byk.json` inside the `<dir>` directory"
        );
        assert_eq!(rows[3].1, "`<name>.byk.json` at an absolute path");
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
            ("<name>".to_string(), "Alias files".to_string()),
            ("other".to_string(), "Alias files elsewhere".to_string()),
        ];
        let lines = plain(&table::two_column(&rows, 14, 80));

        assert_eq!(lines[0].find("Alias files"), lines[1].find("Alias files"));
        assert!(lines[0].starts_with("  <name>"));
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
                        source: "test".into(),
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
                .contains("run `byk -c list` to see all aliases")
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
        assert!(!lines.iter().any(|line| line.contains("byk -c list")));
    }

    #[test]
    fn a_builtin_name_is_just_an_alias_name_now() {
        // 名字不再被内置命令占住：叫 `list` 的别名照常列出来
        let merged = merged_with(&["list", "sprout"]);

        assert_eq!(
            plain(&alias_lines(&merged)),
            vec!["Aliases:", "  list    echo hi", "  sprout  echo hi"]
        );
    }
}
