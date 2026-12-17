//! `byk -c paths`：byk 在 CLI 主目录里用的三个位置。
//!
//! 只回答「在哪」：不扫别名文件、不创建任何东西。单个别名文件的路径走
//! `byk -c file <目标> path`，所以这里不接受任何名字。

use std::path::PathBuf;

use colored::Colorize;
use serde::Serialize;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::output::table;
use crate::utils::io::write_stdout;
use crate::utils::json;

const USAGE: Text = Text::new("byk -c paths [OPTIONS]", "byk -c paths [选项]");

/// `paths` 的返回体：CLI 主目录下的三个位置，字段名与文本标签一一对应。
#[derive(Serialize)]
struct PathsResponse {
    root: PathBuf,
    alias: PathBuf,
    config: PathBuf,
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--json" => Some(tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        )),
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// 只有开关，没有位置参数；`-` 开头时补本命令的选项。
pub(crate) fn complete(_args: &[String], partial: &str) -> Vec<String> {
    ["--json", "--help", "-h"]
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((first, rest)) = args.split_first() else {
        return report(false, layout);
    };

    if matches!(first.as_str(), "-h" | "--help") {
        if let Some(extra) = rest.first() {
            return Err(trf!(
                "help takes no arguments, got {:?}",
                "help 不接受参数，多出 {:?}",
                extra
            ));
        }
        return write_stdout(help().as_bytes());
    }
    if first == "--json" {
        if let Some(extra) = rest.first() {
            return Err(trf!(
                "`paths` only takes `--json`, got an extra: {}",
                "`paths` 只接受 `--json`，多出：{}",
                extra
            ));
        }
        return report(true, layout);
    }
    if first.starts_with('-') {
        return Err(trf!(
            "Unknown option: {}\nHint: run `byk -c paths -h`",
            "未知选项：{}\n提示：运行 `byk -c paths -h`",
            first
        ));
    }

    // 旧的 `paths <name>` 已经去掉：取单个文件的路径交给 `file`
    Err(trf!(
        "`paths` takes no arguments, got {:?}\nHint: use `byk -c file <target> path` for one alias file's path",
        "`paths` 不接受参数，多出：{:?}\n提示：取单个别名文件的路径用 `byk -c file <目标> path`",
        first
    ))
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
        alias: layout.alias_dir(),
        config: layout.config_path(),
    }
}

/// 三个位置一行一个；前后各一空行，与其它内置命令的报告同形。
fn render(response: &PathsResponse) -> String {
    let mut output = String::from("\n");
    output.push_str(&format!(
        "{}: {}\n",
        tr!("CLI Home", "CLI 主目录").yellow(),
        response.root.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Alias", "别名").yellow(),
        response.alias.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Config", "配置").yellow(),
        response.config.display()
    ));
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
        "Print the directories byk uses under its CLI home.\n\nNothing is scanned and nothing is created; for one alias file's path use `byk -c file <target> path`.\n\n",
        "打印 byk 在 CLI 主目录里使用的目录。\n\n不扫描别名文件，也不创建任何东西；取单个别名文件的路径用 `byk -c file <目标> path`。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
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

    #[test]
    fn response_matches_the_three_labels() {
        let layout = layout();
        let value = serde_json::to_value(response(&layout)).unwrap();
        assert_eq!(
            value,
            json!({
                "root": layout.root_dir,
                "alias": layout.alias_dir(),
                "config": layout.config_path(),
            })
        );
    }

    #[test]
    fn render_is_blank_padded_and_has_no_files() {
        let text = render(&response(&layout()));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[0], "");
        assert_eq!(lines[4], "");
        assert_eq!(lines[1].split(':').next(), Some("CLI Home"));
        assert_eq!(lines[2].split(':').next(), Some("Alias"));
        assert_eq!(lines[3].split(':').next(), Some("Config"));
    }

    #[test]
    fn positional_arguments_point_at_file_path() {
        let error = run(&args(&["root"]), &layout()).unwrap_err();
        assert!(error.contains("takes no arguments"), "{error}");
        assert!(error.contains("byk -c file <target> path"), "{error}");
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
    fn completion_offers_only_the_two_options() {
        assert_eq!(complete(&[], "-"), vec!["--json", "--help", "-h"]);
        assert_eq!(complete(&[], "--j"), vec!["--json"]);
        assert!(complete(&[], "root").is_empty());
    }
}
