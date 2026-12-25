//! `byk -c check`：扫描别名文件，按文件汇总问题。
//!
//! 文本与 `--json` 是同一份数据的两种形态：两者都按有没有问题决定退出码，
//! `--json` 不会把问题变成成功。stdout 只放报告，设置文件的告警走 stderr。

use std::collections::BTreeMap;
use std::path::Path;

use colored::Colorize;
use serde::Serialize;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::output::table;
use crate::resolve::{self, Diagnostic, DiagnosticReport, Level, ScannedAliases};
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;
use crate::utils::json;

const USAGE: Text = Text::new("byk -c check [OPTIONS]", "byk -c check [选项]");

/// `check --json` 的返回体：扫描诊断，供编辑器直接映射到问题面板。
///
/// 发现问题不影响这一份载荷的完整性：调用方读 `items` 与退出码，不必把
/// “有问题”与“请求失败”两种非零混在一起。
#[derive(Serialize)]
struct CheckResponse {
    scanned: usize,
    errors: usize,
    warnings: usize,
    /// `byk.config.json` 里被跳过的域条目；文本形态把它们打在 stderr。
    #[serde(rename = "configWarnings")]
    config_warnings: Vec<String>,
    items: Vec<CheckItem>,
}

#[derive(Serialize)]
struct CheckItem {
    level: &'static str,
    path: String,
    message: String,
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--json" => Some(json_description()),
        "--help" | "-h" => Some(help_description()),
        _ => None,
    }
}

/// 补全候选：没有位置参数，只补自己的开关。
pub(crate) fn complete(_args: &[String], partial: &str) -> Vec<String> {
    if !partial.starts_with('-') {
        return Vec::new();
    }
    ["--json", "--help", "-h"]
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let json = args.iter().any(|arg| arg.as_str() == "--json");
    let mut rest = args.iter().filter(|arg| arg.as_str() != "--json");

    if let Some(first) = rest.next() {
        if is_help_flag(first) {
            if rest.next().is_some() {
                return Err(tr!("help takes no arguments", "help 不接受参数").to_string());
            }
            write_stdout(help().as_bytes())?;
            return Ok(0);
        }
        return Err(if first.starts_with('-') {
            trf!(
                "Unknown option: {}\nHint: run `byk -c check -h`",
                "未知选项：{}\n提示：运行 `byk -c check -h`",
                first
            )
        } else {
            tr!("takes no arguments", "不接受参数").to_string()
        });
    }

    report(json, layout)
}

/// 扫描并输出报告；`json` 为真输出 JSON，否则文本。
/// 两种形态都按有没有问题决定退出码（干净 0，有问题 1），`--json` 不是例外。
pub(crate) fn report(json: bool, layout: &PathLayout) -> Result<i32, String> {
    let warnings = layout.domain_warnings();
    let scanned = resolve::load_scanned_aliases(layout);
    // 两种形态都是 CI 的判决：有问题就退 1，`--json` 不是例外
    let code = if scanned.report.is_clean() && warnings.is_empty() {
        0
    } else {
        1
    };

    if json {
        let response = CheckResponse {
            scanned: scanned.report.scanned,
            errors: scanned.report.error_count(),
            warnings: scanned.report.warning_count(),
            config_warnings: warnings.to_vec(),
            items: scanned
                .report
                .items
                .iter()
                .map(|item| CheckItem {
                    level: match item.level {
                        Level::Error => "error",
                        Level::Warning => "warning",
                    },
                    path: item.path.to_string_lossy().into_owned(),
                    message: item.message.clone(),
                })
                .collect(),
        };
        write_stdout(json::pretty_line(&response)?.as_bytes())?;
        return Ok(code);
    }

    // 设置文件里的域条目写坏了走 stderr：stdout 留给别名文件报告，管道里两件事不混
    for warning in warnings {
        eprintln!("{}", warning);
    }

    write_stdout(format_report(&scanned, !warnings.is_empty()).as_bytes())?;
    Ok(code)
}

fn is_help_flag(token: &str) -> bool {
    matches!(token, "-h" | "--help")
}

fn help() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Check alias files for problems. Exits 1 when there are problems, with or without --json.\n\n",
        "检查别名文件的问题。不论是否加 --json，有问题都退出 1。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&table::section(
        tr!("Options:", "选项:"),
        &[
            ("--json".to_string(), json_description()),
            ("--help, -h".to_string(), help_description()),
        ],
    ));
    output.push('\n');
    output
}

fn json_description() -> &'static str {
    tr!(
        "Print the same data as JSON instead of text",
        "以 JSON 打印同样的数据，而不是文本"
    )
}

fn help_description() -> &'static str {
    tr!("Show this help", "显示此帮助")
}

/// `config_dirty` 为真时把「没问题」限定到别名文件——设置文件的告警在 stderr，
/// 只写「no problems」会和上面那几行自相矛盾。
fn format_report(loaded: &ScannedAliases, config_dirty: bool) -> String {
    let report = &loaded.report;
    let mut output = String::new();

    if report.is_clean() {
        let scope = if config_dirty {
            tr!("no problems in alias files.", "别名文件没有问题。")
        } else {
            tr!("no problems.", "没有问题。")
        };
        output.push_str(&trf!(
            "Scanned {}; {}\n",
            "已扫描 {}；{}\n",
            files_phrase(report.scanned),
            scope
        ));
        return output;
    }

    let problem_files = report.problem_file_count();
    let count = if problem_files == 1 {
        tr!("has", "有")
    } else {
        tr!("have", "有")
    };
    output.push_str(&trf!(
        "Scanned {0}; {1} {2} problems ({3}).\n\n",
        "已扫描 {0}；{1} 个文件{2}问题（{3}）。\n\n",
        files_phrase(report.scanned),
        problem_files,
        count,
        counts_phrase(report)
    ));

    let mut groups: BTreeMap<&Path, Vec<&Diagnostic>> = BTreeMap::new();
    for diagnostic in &report.items {
        groups
            .entry(diagnostic.path.as_path())
            .or_default()
            .push(diagnostic);
    }
    for diagnostics in groups.values_mut() {
        diagnostics.sort_by(|a, b| a.level.cmp(&b.level).then(a.message.cmp(&b.message)));
    }

    for (path, diagnostics) in groups {
        output.push_str(&format!("{}\n", path.display().to_string().bold()));
        for diagnostic in diagnostics {
            // 消息里可能带 `\nHint: ...`：续行缩进到消息起始列，否则建议会
            // 顶格跑出来，看着像下一条诊断
            let (label, width) = match diagnostic.level {
                Level::Error => {
                    let text = tr!("error", "错误");
                    (text.red().bold().to_string(), get_display_width(text))
                }
                Level::Warning => {
                    let text = tr!("warning", "警告");
                    (text.yellow().bold().to_string(), get_display_width(text))
                }
            };
            let mut lines = diagnostic.message.split('\n');
            if let Some(first) = lines.next() {
                output.push_str(&format!("  {}: {}\n", label, first));
            }
            for line in lines {
                output.push_str(&format!("{}{}\n", " ".repeat(2 + width + 2), line));
            }
        }
        output.push('\n');
    }

    output
}

fn files_phrase(count: usize) -> String {
    if count == 1 {
        tr!("1 alias file", "1 个别名文件").to_string()
    } else {
        trf!("{} alias files", "{} 个别名文件", count)
    }
}

fn counts_phrase(report: &DiagnosticReport) -> String {
    let mut parts = Vec::new();
    let errors = report.error_count();
    if errors > 0 {
        parts.push(trf!(
            "{} error{}",
            "{} 个错误{}",
            errors,
            if errors == 1 { "" } else { tr!("s", "") }
        ));
    }
    let warnings = report.warning_count();
    if warnings > 0 {
        parts.push(trf!(
            "{} warning{}",
            "{} 个警告{}",
            warnings,
            if warnings == 1 { "" } else { tr!("s", "") }
        ));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_check")
    }

    fn loaded(scanned: usize, items: Vec<Diagnostic>) -> ScannedAliases {
        ScannedAliases {
            files: Vec::new(),
            report: DiagnosticReport { scanned, items },
        }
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
    fn clean_report_has_no_details() {
        let text = strip_ansi(&format_report(&loaded(3, Vec::new()), false));
        assert_eq!(text, "Scanned 3 alias files; no problems.\n");
    }

    #[test]
    fn config_dirty_narrows_the_clean_sentence() {
        let text = strip_ansi(&format_report(&loaded(1, Vec::new()), true));
        assert_eq!(text, "Scanned 1 alias file; no problems in alias files.\n");
    }

    #[test]
    fn groups_by_path_and_orders_by_level() {
        let path = PathBuf::from("/tmp/ops.byk.json");
        let text = strip_ansi(&format_report(
            &loaded(
                1,
                vec![
                    Diagnostic::warning(&path, "warn one"),
                    Diagnostic::error(&path, "boom"),
                ],
            ),
            false,
        ));
        assert_eq!(
            text,
            "Scanned 1 alias file; 1 has problems (1 error, 1 warning).\n\n/tmp/ops.byk.json\n  error: boom\n  warning: warn one\n\n"
        );
    }

    #[test]
    fn continuation_lines_align_with_the_message() {
        let path = PathBuf::from("/tmp/ops.byk.json");
        let text = strip_ansi(&format_report(
            &loaded(
                1,
                vec![
                    Diagnostic::warning(&path, "first line\nHint: read this"),
                    Diagnostic::error(&path, "boom\nHint: fix it"),
                ],
            ),
            false,
        ));

        // 续行缩进到消息起始列，否则 `Hint:` 会顶格，看着像下一条诊断
        assert!(
            text.contains("  warning: first line\n           Hint: read this\n"),
            "{text}"
        );
        assert!(
            text.contains("  error: boom\n         Hint: fix it\n"),
            "{text}"
        );
    }

    #[test]
    fn positional_arguments_are_refused() {
        let error = run(&["extra".to_string()], &layout()).unwrap_err();
        assert_eq!(error, "takes no arguments");
    }

    #[test]
    fn unknown_options_name_the_flag() {
        let error = run(&["--bogus".to_string()], &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
        assert!(error.contains("byk -c check -h"), "{error}");
    }

    #[test]
    fn help_takes_no_arguments() {
        let error = run(&["-h".to_string(), "extra".to_string()], &layout()).unwrap_err();
        assert_eq!(error, "help takes no arguments");
    }

    #[test]
    fn help_runs_with_or_without_json() {
        assert_eq!(run(&["-h".to_string()], &layout()).unwrap(), 0);
        assert_eq!(
            run(&["--json".to_string(), "-h".to_string()], &layout()).unwrap(),
            0
        );
    }

    #[test]
    fn help_page_states_the_exit_rule() {
        let text = strip_ansi(&help());
        assert!(text.contains("Usage: byk -c check [OPTIONS]"), "{text}");
        assert!(text.contains("Exits 1 when there are problems"), "{text}");
        assert!(text.contains("--json"), "{text}");
    }

    #[test]
    fn completion_covers_own_flags_only() {
        assert_eq!(complete(&[], "-"), vec!["--json", "--help", "-h"]);
        assert_eq!(complete(&[], "--j"), vec!["--json"]);
        assert!(complete(&[], "x").is_empty());
    }
}
