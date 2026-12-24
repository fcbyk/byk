//! `byk -c check`：扫描别名文件，按文件汇总问题。
//!
//! 文本与 `--json` 是同一份数据的两种形态：两者都按有没有问题决定退出码，
//! `--json` 不会把问题变成成功。stdout 只放报告，设置文件的告警走 stderr。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use colored::Colorize;
use serde::Serialize;

use crate::completion::address;
use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::output::table;
use crate::resolve::{self, Diagnostic, DiagnosticReport, Level, ScannedAliases};
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;
use crate::utils::json;
use crate::utils::path::{canonical, expand_home};

const USAGE: Text = Text::new("byk -c check [DIR] [OPTIONS]", "byk -c check [目录] [选项]");

/// `check --json` 的返回体：扫描诊断，供编辑器直接映射到问题面板。
///
/// 发现问题不影响这一份载荷的完整性：调用方读 `items` 与退出码，不必把
/// “有问题”与“请求失败”两种非零混在一起。
#[derive(Serialize)]
struct CheckResponse {
    scanned: usize,
    errors: usize,
    warnings: usize,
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

/// 补全候选：选项旗标，或尚未给出的目录参数。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial.starts_with('-') {
        return ["--json", "--help", "-h"]
            .into_iter()
            .filter(|flag| flag.starts_with(partial))
            .map(str::to_string)
            .collect();
    }
    if args.iter().any(|arg| !arg.starts_with('-')) {
        return Vec::new();
    }
    address::complete_dir_args(partial, layout)
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let json = args.iter().any(|arg| arg.as_str() == "--json");
    let rest: Vec<&String> = args.iter().filter(|arg| arg.as_str() != "--json").collect();

    if let Some(first) = rest.first() {
        if is_help_flag(first) {
            if rest.len() > 1 {
                return Err(tr!("help takes no arguments", "help 不接受参数").to_string());
            }
            write_stdout(help().as_bytes())?;
            return Ok(0);
        }
        if let Some(option) = rest.iter().find(|arg| arg.starts_with('-')) {
            return Err(trf!(
                "Unknown option: {}\nHint: run `byk -c check -h`",
                "未知选项：{}\n提示：运行 `byk -c check -h`",
                option
            ));
        }
    }

    if rest.len() > 1 {
        return Err(tr!(
            "check takes at most one directory\nHint: `byk -c check [dir] [--json]`",
            "check 最多接受一个目录参数\n提示：`byk -c check [目录] [--json]`"
        )
        .to_string());
    }

    let scanned = match rest.first() {
        Some(dir) => {
            let dir = resolve_check_dir(layout, dir)?;
            resolve::scan_alias_dir(layout, &dir)
        }
        None => resolve::load_tapped_scanned(layout),
    };
    // 两种形态都是 CI 的判决：有问题就退 1，`--json` 不是例外
    let code = if scanned.report.is_clean() { 0 } else { 1 };

    if json {
        let response = CheckResponse {
            scanned: scanned.report.scanned,
            errors: scanned.report.error_count(),
            warnings: scanned.report.warning_count(),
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

    write_stdout(format_report(&scanned).as_bytes())?;
    Ok(code)
}

/// 目录参数解析成干净的绝对路径：支持相对 cwd、`~` 与 `.`；不存在或不是目录直接报错。
fn resolve_check_dir(layout: &PathLayout, raw: &str) -> Result<PathBuf, String> {
    let expanded = expand_home(raw);
    let dir = if expanded.is_absolute() {
        expanded
    } else {
        layout.work_dir().join(expanded)
    };

    match fs::metadata(&dir) {
        Ok(metadata) if metadata.is_dir() => Ok(canonical(&dir)),
        Ok(_) => Err(trf!("Not a directory: {}", "不是目录：{}", dir.display())),
        Err(e) => Err(trf!(
            "Cannot access directory {}: {}",
            "无法访问目录 {}：{}",
            dir.display(),
            e
        )),
    }
}

fn is_help_flag(token: &str) -> bool {
    matches!(token, "-h" | "--help")
}

fn help() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Check alias files for problems. Without DIR only registered tap alias files are checked; with DIR all *.byk.json files in that directory are checked (not recursive). Exits 1 when there are problems, with or without --json.\n\n",
        "检查别名文件的问题。不带目录时只检查已注册的 tap 别名文件；指定目录（如 . 或某个路径）时检查该目录下的所有 *.byk.json 文件（不递归）。不论是否加 --json，有问题都退出 1。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&table::section(
        tr!("Arguments:", "参数:"),
        &[(dir_label(), dir_description())],
    ));
    output.push('\n');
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

fn dir_label() -> String {
    tr!("DIR", "目录").to_string()
}

fn dir_description() -> &'static str {
    tr!(
        "Check all *.byk.json files in this directory instead of taps",
        "检查该目录下所有 *.byk.json 文件，而不是 tap 文件"
    )
}

fn format_report(loaded: &ScannedAliases) -> String {
    let report = &loaded.report;
    let mut output = String::new();

    if report.is_clean() {
        output.push_str(&trf!(
            "Scanned {}; no problems.\n",
            "已扫描 {}；没有问题。\n",
            files_phrase(report.scanned)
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
        let text = strip_ansi(&format_report(&loaded(3, Vec::new())));
        assert_eq!(text, "Scanned 3 alias files; no problems.\n");
    }

    #[test]
    fn groups_by_path_and_orders_by_level() {
        let path = PathBuf::from("/tmp/ops.byk.json");
        let text = strip_ansi(&format_report(&loaded(
            1,
            vec![
                Diagnostic::warning(&path, "warn one"),
                Diagnostic::error(&path, "boom"),
            ],
        )));
        assert_eq!(
            text,
            "Scanned 1 alias file; 1 has problems (1 error, 1 warning).\n\n/tmp/ops.byk.json\n  error: boom\n  warning: warn one\n\n"
        );
    }

    #[test]
    fn continuation_lines_align_with_the_message() {
        let path = PathBuf::from("/tmp/ops.byk.json");
        let text = strip_ansi(&format_report(&loaded(
            1,
            vec![
                Diagnostic::warning(&path, "first line\nHint: read this"),
                Diagnostic::error(&path, "boom\nHint: fix it"),
            ],
        )));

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
    fn multiple_directories_are_refused() {
        for args in [
            vec!["a".to_string(), "b".to_string()],
            vec!["--json".to_string(), "a".to_string(), "b".to_string()],
        ] {
            let error = run(&args, &layout()).unwrap_err();
            assert!(error.contains("at most one directory"), "{error}");
        }
    }

    #[test]
    fn missing_or_non_directory_argument_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(tmp.path().to_path_buf(), tmp.path().to_path_buf());

        let missing = run(&["nope".to_string(), "--json".to_string()], &layout).unwrap_err();
        assert!(missing.contains("Cannot access directory"), "{missing}");

        let file = tmp.path().join("a.byk.json");
        fs::write(&file, "{}").unwrap();
        let not_dir = run(&[file.to_string_lossy().into_owned()], &layout).unwrap_err();
        assert!(not_dir.contains("Not a directory"), "{not_dir}");
    }

    #[test]
    fn resolve_check_dir_supports_dot_and_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().join("work");
        fs::create_dir_all(work.join("sub")).unwrap();
        let layout = PathLayout::from_dirs(tmp.path().to_path_buf(), work.clone());

        assert_eq!(resolve_check_dir(&layout, ".").unwrap(), canonical(&work));
        assert_eq!(
            resolve_check_dir(&layout, "sub").unwrap(),
            canonical(&work.join("sub"))
        );
    }

    #[test]
    fn unknown_options_name_the_flag() {
        let error = run(&["--bogus".to_string()], &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
        assert!(error.contains("byk -c check -h"), "{error}");
        // 位置参数之后再写未知选项也同样拦截
        let error = run(&[".".to_string(), "--bogus".to_string()], &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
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
    fn help_page_states_scope_and_exit_rule() {
        let text = strip_ansi(&help());
        assert!(
            text.contains("Usage: byk -c check [DIR] [OPTIONS]"),
            "{text}"
        );
        assert!(text.contains("tap alias files"), "{text}");
        assert!(text.contains("Exits 1 when there are problems"), "{text}");
        assert!(text.contains("--json"), "{text}");
    }

    #[test]
    fn completion_covers_flags_and_one_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().join("work");
        fs::create_dir_all(work.join("ops")).unwrap();
        fs::write(work.join("ops.byk.json"), "{}").unwrap();
        let layout = PathLayout::from_dirs(tmp.path().to_path_buf(), work);

        assert_eq!(complete(&[], "-", &layout), vec!["--json", "--help", "-h"]);
        assert_eq!(complete(&[], "--j", &layout), vec!["--json"]);
        assert_eq!(complete(&[], "", &layout), vec![".", "ops/"]);
        assert_eq!(complete(&[], "op", &layout), vec!["ops/"]);
        // 已经给过一个目录就不再补第二个
        assert!(complete(&["ops".to_string()], "", &layout).is_empty());
        // 但选项仍可补
        assert_eq!(
            complete(&["ops".to_string()], "-", &layout),
            vec!["--json", "--help", "-h"]
        );
    }
}
