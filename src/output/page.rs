//! `byk` 的两页输出：整页帮助、直接执行分组时的子别名清单。
//!
//! 裸 `byk` 与 `-h` 输出一字不差：banner、两条用法、选项、内置命令、别名与三行末尾提示。
//! 内容随目录与机器变化，都要扫别名文件，所以这一页不是常量。
//! 只打快照，不刷新、不发网络请求——管道里跑同样安全。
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
    "byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]...",
    "byk [选项] [别名 [子别名]...] [参数]...",
);

const COMMAND_USAGE: Text = Text::new("byk -c [COMMAND] [ARGS]...", "byk -c [命令] [参数]...");

pub fn run(layout: &PathLayout, commands: &[(&str, &str)]) -> i32 {
    for line in page(layout, commands) {
        println!("{line}");
    }
    0
}

/// 整页的行；`run` 只负责打印。
fn page(layout: &PathLayout, commands: &[(&str, &str)]) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report(layout);
    page_with(&loaded, commands)
}

/// 指定工作目录的整页输出，供测试隔离当前目录里的别名文件。
#[cfg(test)]
fn page_at(layout: &PathLayout, cwd: &std::path::Path, commands: &[(&str, &str)]) -> Vec<String> {
    let loaded = resolve::load_merged_aliases_report_at(layout, cwd);
    page_with(&loaded, commands)
}

fn page_with(loaded: &resolve::LoadedAliases, commands: &[(&str, &str)]) -> Vec<String> {
    let problems = loaded.report.problem_file_count();

    let mut lines = vec![String::new()];
    lines.extend(banner::lines(problems));
    lines.push(String::new());

    let terminal_width = display::get_terminal_width() as usize;

    lines.extend(table::usage_lines(USAGE.get(), terminal_width));
    lines.extend(table::indented_usage_lines(
        COMMAND_USAGE.get(),
        terminal_width,
    ));

    lines.push(String::new());
    lines.push(tr!("Options:", "选项:").green().bold().to_string());
    let options = option_rows();
    let option_width = options
        .iter()
        .map(|(label, _)| display::get_display_width(label))
        .max()
        .unwrap_or(0);
    lines.extend(table::two_column(&options, option_width, terminal_width));

    lines.push(String::new());
    lines.push(tr!("Commands:", "命令:").green().bold().to_string());
    let command_rows = command_rows(commands);
    let command_width = command_rows
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    lines.extend(table::two_column(
        &command_rows,
        command_width,
        terminal_width,
    ));

    let aliases = alias_lines(&loaded.merged);
    if !aliases.is_empty() {
        lines.push(String::new());
        lines.extend(aliases);
    }
    lines.push(String::new());
    lines.extend(footer_hints());
    lines.push(String::new());

    lines
}

fn command_rows(commands: &[(&str, &str)]) -> Vec<(String, String)> {
    commands
        .iter()
        .map(|(name, description)| (name.to_string(), description.to_string()))
        .collect()
}

fn footer_hints() -> Vec<String> {
    [
        tr!(
            "Run `byk -c tap` to see registered taps.",
            "使用 byk -c tap 查看已注册的tap。"
        ),
        tr!(
            "Relative paths after --scope must start with `./`; a bare name is a tap.",
            "--scope选项后的相对路径必须以 `./` 开头，裸名字表示一个tap。"
        ),
        tr!(
            "Each command explains its own arguments: byk -c <COMMAND> -h.",
            "每个命令自行说明参数：byk -c <命令> -h。"
        ),
    ]
    .into_iter()
    .map(|hint| hint.dimmed().to_string())
    .collect()
}

fn option_rows() -> Vec<(String, String)> {
    [
        ("-V, --version", tr!("Print version", "打印版本")),
        ("-h, --help", tr!("Print help", "打印帮助")),
        (
            tr!("    --scope <TAP | PATH>", "    --scope <TAP | 路径>"),
            tr!(
                "Run aliases from one tap or file only",
                "只在单个 tap 或文件里运行别名"
            ),
        ),
        (
            "    --only-resolve",
            tr!(
                "Print an alias's resolved JSON without running it",
                "把别名解析成 JSON 而不执行"
            ),
        ),
        (
            tr!("-l, --list [COUNT]", "-l, --list [数量]"),
            tr!("List aliases in the merge space", "列出合并空间里的别名"),
        ),
        (
            tr!("-c <COMMAND>", "-c <命令>"),
            tr!("Run a builtin command", "运行内置命令"),
        ),
    ]
    .into_iter()
    .map(|(label, desc)| (label.to_string(), desc.to_string()))
    .collect()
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
                "run `byk --list` to see all aliases",
                "运行 `byk --list` 查看全部别名"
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
    use crate::model::taps;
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

    const TEST_BUILTINS: &[(&str, &str)] = &[
        ("check", "check alias files for problems"),
        ("completion", "manage shell completion"),
        ("lang", "show or set the interface language"),
    ];

    #[test]
    fn page_orders_usage_options_commands_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let demo = tmp.path().join("demo.byk.json");
        std::fs::write(&demo, r#"{"hello": "echo hi"}"#).unwrap();
        // 合并空间只装 tap：帮助页要展示的别名来自注册表
        taps::set(&layout.config_path(), "demo", &demo).unwrap();

        let lines = plain(&page_at(&layout, tmp.path(), TEST_BUILTINS));

        assert!(position(&lines, "Usage:") < position(&lines, "Options:"));
        assert!(position(&lines, "Options:") < position(&lines, "Commands:"));
        assert!(position(&lines, "Commands:") < position(&lines, "Aliases:"));
        // 文件清单搬到了 `--scope` 那一页，帮助页里不该再出现
        assert!(!lines.iter().any(|line| line.starts_with("Files:")));

        // banner 空一行后只列两条用法：第二条不带 `Usage:` 前缀，缩进对齐正文
        let usage_start = position(&lines, "Usage:");
        assert_eq!(lines[usage_start - 1], "");
        assert_eq!(lines[usage_start - 2], "-----------------------------");
        let indent = " ".repeat(display::get_display_width(tr!("Usage:", "用法:")) + 1);
        assert_eq!(
            &lines[usage_start..usage_start + 4],
            [
                "Usage: byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]...".to_string(),
                format!("{indent}byk -c [COMMAND] [ARGS]..."),
                String::new(),
                "Options:".to_string(),
            ]
        );
        // 末尾连续三行提示，前面空一行、最后留一个空行
        assert_footer_hints(&lines);
    }

    #[test]
    fn a_page_without_aliases_still_shows_commands_and_footer() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());

        let lines = plain(&page_at(&layout, tmp.path(), TEST_BUILTINS));

        assert!(!lines.iter().any(|line| line.starts_with("Aliases:")));
        assert!(position(&lines, "Options:") < position(&lines, "Commands:"));
        assert!(lines.iter().any(|line| line.starts_with("  check ")));
        assert_footer_hints(&lines);
    }

    fn assert_footer_hints(lines: &[String]) {
        assert_eq!(lines[lines.len() - 5], "");
        assert_eq!(
            &lines[lines.len() - 4..],
            [
                "Run `byk -c tap` to see registered taps.",
                "Relative paths after --scope must start with `./`; a bare name is a tap.",
                "Each command explains its own arguments: byk -c <COMMAND> -h.",
                "",
            ]
        );
    }

    #[test]
    fn page_starts_with_the_banner() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_at(tmp.path());
        let lines = plain(&page_at(&layout, tmp.path(), TEST_BUILTINS));

        assert_eq!(lines[0], "");
        assert!(lines[2].starts_with("BYK v"));
        assert!(lines.iter().any(|line| line.starts_with("Usage: byk")));
    }

    #[test]
    fn an_empty_space_drops_the_whole_block() {
        // 内置命令有独立段，所以别名段的空态真的会出现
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
        let lines = plain(&page_at(&layout, tmp.path(), TEST_BUILTINS));

        let column = |needle: &str| {
            lines
                .iter()
                .find(|line| line.contains(needle))
                .and_then(|line| line.find(needle))
                .unwrap()
        };
        assert_eq!(
            column("Print version"),
            column("Run aliases from one tap or file only")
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
                .contains("run `byk --list` to see all aliases")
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
        assert!(!lines.iter().any(|line| line.contains("byk --list")));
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
