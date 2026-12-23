//! `byk -c paths`：byk 在 CLI 主目录里用的两个位置。
//!
//! 只回答「在哪」：不扫别名文件、不创建任何东西。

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

const USAGE: Text = Text::new("byk -c paths [OPTIONS]", "byk -c paths [选项]");

/// `paths` 的返回体：CLI 主目录下的两个位置，字段名与文本标签一一对应。
#[derive(Serialize)]
struct PathsResponse {
    root: PathBuf,
    config: PathBuf,
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--json" => Some(tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        )),
        "alias-files" => Some(tr!(
            "Print the absolute paths of every scanned alias file",
            "打印每个扫描到的别名文件的绝对路径"
        )),
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// `alias-files` 是位置参数，`--json`/`-h` 是选项；`-` 开头时补本命令的选项。
pub(crate) fn complete(_args: &[String], partial: &str) -> Vec<String> {
    ["alias-files", "--json", "--help", "-h"]
        .into_iter()
        .filter(|candidate| candidate.starts_with(partial))
        .map(str::to_string)
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let mut json = false;
    let mut alias_files = false;
    let mut show_help = false;
    let mut extras: Vec<&str> = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => show_help = true,
            "--json" => json = true,
            "alias-files" => alias_files = true,
            other => extras.push(other),
        }
    }

    if show_help {
        if let Some(extra) = extras.first() {
            return Err(trf!(
                "help takes no arguments, got {:?}",
                "help 不接受参数，多出 {:?}",
                extra
            ));
        }
        return write_stdout(help().as_bytes());
    }

    if alias_files {
        if let Some(flag) = extras.first().filter(|word| word.starts_with('-')) {
            return Err(trf!(
                "Unknown option: {}\nHint: run `byk -c paths -h`",
                "未知选项：{}\n提示：运行 `byk -c paths -h`",
                flag
            ));
        }
        if let Some(extra) = extras.first() {
            return Err(trf!(
                "`paths alias-files` takes no arguments, got {:?}",
                "`paths alias-files` 不接受参数，多出：{:?}",
                extra
            ));
        }
        return report_alias_files(json, layout);
    }

    if let Some(extra) = extras.first() {
        if extra.starts_with('-') {
            return Err(trf!(
                "Unknown option: {}\nHint: run `byk -c paths -h`",
                "未知选项：{}\n提示：运行 `byk -c paths -h`",
                extra
            ));
        }
        if json {
            return Err(trf!(
                "`paths` only takes `--json`, got an extra: {}",
                "`paths` 只接受 `--json`，多出：{}",
                extra
            ));
        }
        // `paths` 不接受位置参数
        return Err(trf!(
            "`paths` takes no arguments, got {:?}",
            "`paths` 不接受参数，多出：{:?}",
            extra
        ));
    }

    report(json, layout)
}

fn report(json: bool, layout: &PathLayout) -> Result<(), String> {
    let response = response(layout);
    if json {
        return write_stdout(json::pretty_line(&response)?.as_bytes());
    }
    write_stdout(render(&response).as_bytes())
}

fn response(layout: &PathLayout) -> PathsResponse {
    PathsResponse {
        root: layout.root_dir.clone(),
        config: layout.config_path(),
    }
}

/// 两个位置一行一个；前后各一空行，与其它内置命令的报告同形。
fn render(response: &PathsResponse) -> String {
    let mut output = String::from("\n");
    output.push_str(&format!(
        "{}: {}\n",
        tr!("CLI Home", "CLI 主目录").yellow(),
        response.root.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Config", "配置").yellow(),
        response.config.display()
    ));
    output.push('\n');
    output
}

fn report_alias_files(json: bool, layout: &PathLayout) -> Result<(), String> {
    let files = resolve::list_alias_files(layout.work_dir(), &Scope::Work);

    if json {
        let map: BTreeMap<String, PathBuf> = files.into_iter().collect();
        return write_stdout(json::pretty_line(&map)?.as_bytes());
    }

    write_stdout(render_alias_files(&files).as_bytes())
}

/// 每行 `key: 绝对路径`，前后各一空行。
fn render_alias_files(files: &[(String, PathBuf)]) -> String {
    let mut output = String::from("\n");
    for (key, path) in files {
        output.push_str(&format!("{}: {}\n", key.as_str().yellow(), path.display()));
    }
    output.push('\n');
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
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Print the directories byk uses under its CLI home.\n\nNothing is scanned and nothing is created.\n\n",
        "打印 byk 在 CLI 主目录里使用的目录。\n\n不扫描别名文件，也不创建任何东西。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&format!(
        "  {}  {}\n\n",
        "alias-files".cyan().bold(),
        tr!(
            "Print the absolute paths of every alias file in the current directory",
            "打印当前目录里每个别名文件的绝对路径"
        )
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &options()));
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
                "config": layout.config_path(),
            })
        );
    }

    #[test]
    fn render_is_blank_padded_and_has_no_files() {
        let text = strip_ansi(&render(&response(&layout())));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert_eq!(lines[0], "");
        assert_eq!(lines[3], "");
        assert_eq!(lines[1].split(':').next(), Some("CLI Home"));
        assert_eq!(lines[2].split(':').next(), Some("Config"));
    }

    #[test]
    fn positional_arguments_are_rejected() {
        let error = run(&args(&["root"]), &layout()).unwrap_err();
        assert!(error.contains("takes no arguments"), "{error}");
    }

    #[test]
    fn unknown_options_name_the_flag() {
        let error = run(&args(&["--bogus"]), &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
    }

    #[test]
    fn json_refuses_extra_words() {
        let error = run(&args(&["--json", "root"]), &layout()).unwrap_err();
        assert!(error.contains("only takes `--json`"), "{error}");
    }

    #[test]
    fn help_takes_no_arguments() {
        let error = run(&args(&["-h", "extra"]), &layout()).unwrap_err();
        assert!(error.contains("help takes no arguments"), "{error}");
    }

    #[test]
    fn known_options_run() {
        let layout = layout();
        assert!(run(&[], &layout).is_ok());
        assert!(run(&args(&["--json"]), &layout).is_ok());
        assert!(run(&args(&["-h"]), &layout).is_ok());
        assert!(run(&args(&["--help"]), &layout).is_ok());
    }

    #[test]
    fn completion_offers_flags_and_alias_files() {
        assert_eq!(complete(&[], "-"), vec!["--json", "--help", "-h"]);
        assert_eq!(complete(&[], "--j"), vec!["--json"]);
        assert_eq!(complete(&[], "alias"), vec!["alias-files"]);
        assert!(complete(&[], "root").is_empty());
    }

    #[test]
    fn render_alias_files_lists_keys_and_paths() {
        let files = vec![
            (
                "work@hello".to_string(),
                PathBuf::from("/tmp/work/hello.byk.json"),
            ),
            (
                "work@ops".to_string(),
                PathBuf::from("/tmp/work/ops.byk.json"),
            ),
        ];
        let text = strip_ansi(&render_alias_files(&files));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert_eq!(lines[0], "");
        assert_eq!(lines[3], "");
        assert_eq!(lines[1].split(':').next(), Some("work@hello"));
        assert!(lines[1].ends_with("/tmp/work/hello.byk.json"), "{text}");
        assert_eq!(lines[2].split(':').next(), Some("work@ops"));
    }

    #[test]
    fn alias_files_lists_only_the_current_directory() {
        let root = tempfile::tempdir().unwrap();
        let cwd = root.path().join("proj");
        std::fs::create_dir_all(&cwd).unwrap();

        let hi = cwd.join("hi.byk.json");
        std::fs::write(&hi, "{}").unwrap();
        // 旧全局目录不再被扫描
        let global = root.path().join("alias");
        std::fs::create_dir_all(&global).unwrap();
        std::fs::write(global.join("ops.byk.json"), "{}").unwrap();

        let layout = PathLayout::from_dirs(root.path().to_path_buf(), cwd);
        let files = resolve::list_alias_files(layout.work_dir(), &Scope::Work);
        assert_eq!(files, vec![("work@hi".to_string(), hi)]);
    }

    #[test]
    fn alias_files_rejects_extra_arguments() {
        let layout = layout();
        let error = run(&args(&["alias-files", "work"]), &layout).unwrap_err();
        assert!(error.contains("takes no arguments"), "{error}");
    }

    #[test]
    fn alias_files_option_order_is_flexible() {
        let layout = layout();
        assert!(run(&args(&["alias-files"]), &layout).is_ok());
        assert!(run(&args(&["--json", "alias-files"]), &layout).is_ok());
        assert!(run(&args(&["alias-files", "--json"]), &layout).is_ok());
    }
}
