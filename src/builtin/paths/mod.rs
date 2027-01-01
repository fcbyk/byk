//! `byk .paths`：固定目标 `cli` / `work` / `alias` 的位置与别名文件清单。
//!
//! 只回答「在哪」：不创建任何东西。`cli` 打印家目录与别名目录；`work` / `alias`
//! 只扫各自目录；单个别名文件的路径走 `byk <目标>.path`。

use std::collections::BTreeMap;
use std::path::PathBuf;

use colored::Colorize;
use serde::Serialize;

use crate::i18n::{Text, tr, trf};
use crate::model::{PathLayout, Scope};
use crate::output::table;
use crate::resolve;
use crate::utils::io::write_stdout;
use crate::utils::json;

const USAGE: Text = Text::new("byk .paths [TARGET] [OPTIONS]", "byk .paths [目标] [选项]");

/// 文件段之间的分隔线；段没有标题，靠 key 的 `work@` / `alias@` 前缀区分。
const SEPARATOR: &str = "---------------------------";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Cli,
    Work,
    Alias,
}

impl Target {
    const ALL: [Target; 3] = [Target::Cli, Target::Work, Target::Alias];

    fn name(self) -> &'static str {
        match self {
            Target::Cli => "cli",
            Target::Work => "work",
            Target::Alias => "alias",
        }
    }

    fn parse(word: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|target| target.name() == word)
    }
}

/// `cli` 的返回体：家目录与别名目录，字段名与文本标签一一对应。
#[derive(Serialize)]
struct PathsResponse {
    root: PathBuf,
    alias: PathBuf,
}

/// 裸执行的返回体：`cli`、`work`、`alias` 三段。
#[derive(Serialize)]
struct AllPathsResponse {
    cli: PathsResponse,
    work: BTreeMap<String, PathBuf>,
    alias: BTreeMap<String, PathBuf>,
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--json" => Some(tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        )),
        "cli" => Some(tr!(
            "Print the home directory and alias directory",
            "打印家目录与别名目录"
        )),
        "work" => Some(tr!(
            "Print the current directory's alias files",
            "打印当前目录的别名文件"
        )),
        "alias" => Some(tr!(
            "Print the alias directory's alias files",
            "打印别名目录的别名文件"
        )),
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// 目标名是位置参数，`--json`/`-h` 是选项；`-` 开头时补本命令的选项。
pub(crate) fn complete(args: &[String], partial: &str) -> Vec<String> {
    if partial.starts_with('-') {
        return ["--json", "--help", "-h"]
            .into_iter()
            .filter(|flag| flag.starts_with(partial))
            .map(str::to_string)
            .collect();
    }
    if args.iter().any(|arg| Target::parse(arg).is_some()) {
        return Vec::new();
    }
    Target::ALL
        .iter()
        .map(|target| target.name().to_string())
        .filter(|name| name.starts_with(partial))
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let mut json = false;
    let mut show_help = false;
    let mut words: Vec<&str> = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => show_help = true,
            "--json" => json = true,
            other => words.push(other),
        }
    }

    if show_help {
        if let Some(extra) = words.first() {
            return Err(trf!(
                "help takes no arguments, got {:?}",
                "help 不接受参数，多出 {:?}",
                extra
            ));
        }
        return write_stdout(help().as_bytes());
    }

    if let Some(flag) = words.first().filter(|word| word.starts_with('-')) {
        return Err(trf!(
            "Unknown option: {}\nHint: run `byk .paths -h`",
            "未知选项：{}\n提示：运行 `byk .paths -h`",
            flag
        ));
    }

    if words.len() > 1 {
        return Err(trf!(
            "`paths` takes at most one target, got {}",
            "`paths` 最多接一个目标，多出 {}",
            words.join(" ")
        ));
    }

    let target = match words.first() {
        None => None,
        Some(word) => Some(Target::parse(word).ok_or_else(|| unknown_target(word))?),
    };

    report(json, target, layout)
}

fn target_names() -> String {
    Target::ALL
        .iter()
        .map(|target| target.name())
        .collect::<Vec<_>>()
        .join(", ")
}

fn unknown_target(name: &str) -> String {
    trf!(
        "unknown target {:?} (expected one of: {})",
        "未知目标 {:?}（可选：{}）",
        name,
        target_names()
    )
}

fn report(json: bool, target: Option<Target>, layout: &PathLayout) -> Result<(), String> {
    match target {
        Some(Target::Cli) => write_cli(json, layout),
        Some(Target::Work) => write_files(json, &alias_files(layout, Scope::Work)),
        Some(Target::Alias) => write_files(json, &alias_files(layout, Scope::Alias)),
        None => {
            let cli = response(layout);
            let work = alias_files(layout, Scope::Work);
            let alias = alias_files(layout, Scope::Alias);
            if json {
                let all = AllPathsResponse { cli, work, alias };
                write_stdout(json::pretty_line(&all)?.as_bytes())
            } else {
                let sections = vec![
                    cli_lines(&cli, layout.home_from_env()),
                    file_lines(&work),
                    file_lines(&alias),
                ];
                write_stdout(render_sections(&sections).as_bytes())
            }
        }
    }
}

fn write_cli(json: bool, layout: &PathLayout) -> Result<(), String> {
    let response = response(layout);
    if json {
        return write_stdout(json::pretty_line(&response)?.as_bytes());
    }
    write_stdout(render_sections(&[cli_lines(&response, layout.home_from_env())]).as_bytes())
}

fn write_files(json: bool, files: &BTreeMap<String, PathBuf>) -> Result<(), String> {
    if json {
        return write_stdout(json::pretty_line(files)?.as_bytes());
    }
    write_stdout(render_files(files).as_bytes())
}

fn render_files(files: &BTreeMap<String, PathBuf>) -> String {
    if files.is_empty() {
        return format!("{}\n", tr!("none", "无").dimmed());
    }
    render_sections(&[file_lines(files)])
}

fn response(layout: &PathLayout) -> PathsResponse {
    PathsResponse {
        root: layout.root_dir.clone(),
        alias: layout.alias_dir(),
    }
}

/// 一个域里扫描到的别名文件：文件 key（带 `work@` / `alias@` 前缀）→ 绝对路径。
fn alias_files(layout: &PathLayout, scope: Scope) -> BTreeMap<String, PathBuf> {
    let Some(root) = layout.root_of(&scope) else {
        return BTreeMap::new();
    };
    resolve::list_alias_files(&root, &scope)
        .into_iter()
        .collect()
}

fn cli_lines(response: &PathsResponse, home_from_env: bool) -> Vec<String> {
    let root = if home_from_env {
        format!("{} (FCBYK_HOME)", response.root.display())
    } else {
        response.root.display().to_string()
    };
    vec![
        format!("{}: {}", tr!("Home directory", "家目录").yellow(), root),
        format!(
            "{}: {}",
            tr!("Alias directory", "别名目录").yellow(),
            response.alias.display()
        ),
    ]
}

fn file_lines(files: &BTreeMap<String, PathBuf>) -> Vec<String> {
    files
        .iter()
        .map(|(key, path)| format!("{}: {}", key.as_str().yellow(), path.display()))
        .collect()
}

/// 每段一行一条，段间用横线分隔，空段跳过；输出不带前后空行。
fn render_sections(sections: &[Vec<String>]) -> String {
    let mut output = String::new();
    let mut first = true;
    for lines in sections {
        if lines.is_empty() {
            continue;
        }
        if !first {
            output.push_str(&format!("{}\n", SEPARATOR.dimmed()));
        }
        first = false;
        for line in lines {
            output.push_str(line);
            output.push('\n');
        }
    }
    output
}

fn options() -> Vec<(String, &'static str)> {
    vec![
        (
            "--json".to_string(),
            tr!(
                "Print the same data as JSON instead of text",
                "以 JSON 打印同样的数据，而不是文本"
            ),
        ),
        (
            "--help, -h".to_string(),
            tr!("Show this help", "显示此帮助"),
        ),
    ]
}

fn help() -> String {
    let targets: Vec<(String, &str)> = Target::ALL
        .iter()
        .map(|target| {
            (
                target.name().to_string(),
                describe(target.name()).unwrap_or(""),
            )
        })
        .collect();

    let mut output = String::from("\n");
    output.push_str(tr!(
        "Print byk's home and alias directories, or list its alias files.\n\nNothing is created; for one alias file's path use `byk <target>.path`.\n\n",
        "打印 byk 的家目录与别名目录，或列出它的别名文件。\n\n不创建任何东西；取单个别名文件的路径用 `byk <目标>.path`。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&table::section(tr!("Targets:", "目标:"), &targets));
    output.push('\n');
    output.push_str(&table::section(tr!("Options:", "选项:"), &options()));
    output.push('\n');
    output.push_str(&format!(
        "{}\n",
        tr!(
            "With no target, prints cli (home and alias directories), work, and alias in order, separated by lines of dashes; empty file lists are skipped.\nAn empty work or alias target prints `none`.",
            "不带目标时按 cli（家目录与别名目录）、work、alias 顺序打印，段间用一行横线分隔；空文件清单会跳过。\n目标域为空时输出 `无`。"
        )
        .dimmed()
    ));
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_builtin_paths")
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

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
    fn response_matches_the_two_labels() {
        let layout = layout();
        let value = serde_json::to_value(response(&layout)).unwrap();
        assert_eq!(
            value,
            json!({
                "root": layout.root_dir,
                "alias": layout.alias_dir(),
            })
        );
    }

    #[test]
    fn cli_section_has_no_blank_padding_and_no_files() {
        let text = strip_ansi(&render_sections(&[cli_lines(&response(&layout()), false)]));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert_eq!(lines[0].split(':').next(), Some("Home directory"));
        assert_eq!(lines[1].split(':').next(), Some("Alias directory"));
        assert!(text.ends_with('\n'), "{text:?}");
        assert!(!text.ends_with("\n\n"), "{text:?}");
        assert!(!text.starts_with('\n'), "{text:?}");
    }

    #[test]
    fn env_root_is_annotated_in_the_cli_section() {
        let response = response(&layout());
        let text = strip_ansi(&render_sections(&[cli_lines(&response, true)]));
        let first = text.lines().next().unwrap();
        assert!(first.ends_with("(FCBYK_HOME)"), "{text}");

        let plain = strip_ansi(&render_sections(&[cli_lines(&response, false)]));
        assert!(!plain.contains("FCBYK_HOME"), "{plain}");
    }

    #[test]
    fn sections_skip_empty_lists_and_separate_non_empty_ones() {
        let cli = vec!["Home directory: /x".to_string()];
        let work = vec!["work@hello: /w/hello.byk.json".to_string()];
        let alias = vec!["alias@ops: /a/ops.byk.json".to_string()];

        let text = strip_ansi(&render_sections(&[cli.clone(), Vec::new(), alias.clone()]));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            vec![
                "Home directory: /x",
                SEPARATOR,
                "alias@ops: /a/ops.byk.json"
            ],
            "{text}"
        );

        let text = strip_ansi(&render_sections(&[cli, work.clone(), alias]));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[1], SEPARATOR);
        assert_eq!(lines[3], SEPARATOR);

        let text = strip_ansi(&render_sections(&[Vec::new(), work]));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines, vec!["work@hello: /w/hello.byk.json"], "{text}");
    }

    #[test]
    fn empty_file_list_renders_none() {
        let text = strip_ansi(&render_files(&BTreeMap::new()));
        assert_eq!(text, "none\n");
    }

    #[test]
    fn unknown_target_lists_the_three_targets() {
        let error = run(&args(&["root"]), &layout()).unwrap_err();
        assert!(error.contains("unknown target \"root\""), "{error}");
        assert!(error.contains("cli, work, alias"), "{error}");
    }

    #[test]
    fn at_most_one_target() {
        let error = run(&args(&["work", "alias"]), &layout()).unwrap_err();
        assert!(error.contains("at most one target"), "{error}");
    }

    #[test]
    fn unknown_options_name_the_flag() {
        let error = run(&args(&["--bogus"]), &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
    }

    #[test]
    fn help_takes_no_arguments() {
        let error = run(&args(&["-h", "extra"]), &layout()).unwrap_err();
        assert!(error.contains("help takes no arguments"), "{error}");
    }

    #[test]
    fn targets_and_options_run_in_any_order() {
        let layout = layout();
        for words in [
            vec![],
            vec!["--json"],
            vec!["cli"],
            vec!["work"],
            vec!["alias"],
            vec!["--json", "cli"],
            vec!["cli", "--json"],
            vec!["work", "--json"],
            vec!["--json", "work"],
            vec!["-h"],
            vec!["--help"],
        ] {
            assert!(run(&args(&words), &layout).is_ok(), "{words:?}");
        }
    }

    #[test]
    fn completion_offers_targets_or_flags() {
        assert_eq!(complete(&[], ""), vec!["cli", "work", "alias"]);
        assert_eq!(complete(&[], "a"), vec!["alias"]);
        assert_eq!(complete(&[], "c"), vec!["cli"]);
        assert!(complete(&[], "root").is_empty());
        assert_eq!(complete(&[], "-"), vec!["--json", "--help", "-h"]);
        assert_eq!(complete(&[], "--j"), vec!["--json"]);
        assert!(complete(&args(&["work"]), "").is_empty());
        assert_eq!(
            complete(&args(&["work"]), "-"),
            vec!["--json", "--help", "-h"]
        );
    }

    #[test]
    fn alias_files_lists_only_the_requested_scope() {
        let root = tempfile::tempdir().unwrap();
        let alias_dir = root.path().join("alias");
        let other_dir = root.path().join("other");
        std::fs::create_dir_all(&alias_dir).unwrap();
        std::fs::create_dir_all(&other_dir).unwrap();

        let hi = alias_dir.join("hi.byk.json");
        let ops = other_dir.join("ops.byk.json");
        std::fs::write(&hi, "{}").unwrap();
        std::fs::write(&ops, "{}").unwrap();

        let layout = PathLayout::from_dirs(root.path().to_path_buf(), alias_dir);
        let files = alias_files(&layout, Scope::Alias);

        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(files.get("alias@hi"), Some(&hi));
        assert!(!files.contains_key("alias@ops"), "{files:?}");
    }
}
