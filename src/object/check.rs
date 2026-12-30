//! `cli.alias.check`：检查别名文件的问题，参数校验后输出文本或 JSON 报告。
//!
//! 文本与 JSON 是同一份数据的两种形态：两者都按有没有问题决定退出码，
//! JSON 不会把问题变成成功。stdout 只放报告。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use colored::Colorize;
use serde::Serialize;

use super::params::{Param, Parsed};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::resolve::{self, Diagnostic, DiagnosticReport, Level, build_builtin_table};
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;
use crate::utils::json;

pub(super) const PARAMS: &[Param] = &[
    Param::optional("path", "string"),
    Param::with_default("format", "text | json", "text"),
];

/// 检查指定路径（目录，或取其所在目录的文件）；省略路径时检查别名基础目录。
///
/// `format`：`text`（默认）输出文本报告，`json` 输出 JSON 报告；退出码透传 check。
pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let json = parse_format(parsed.value("format"))?;
    let dir = check_dir(parsed.get("path"), layout)?;
    let code = report(json, layout, &dir)?;
    Ok(Outcome::from_code(code))
}

fn check_dir(path: Option<&str>, layout: &PathLayout) -> Result<PathBuf, String> {
    match path {
        // 默认的 base 不存在时与原来一致：按空目录检查。
        None => Ok(layout.alias_dir()),
        Some(_) => {
            let target = crate::output::paths::alias_target(path, &layout.alias_dir())?;
            resolve::resolve_alias_dir(&target)
        }
    }
}

fn parse_format(format: &str) -> Result<bool, String> {
    match format {
        "text" => Ok(false),
        "json" => Ok(true),
        other => Err(trf!(
            "alias.check takes text or json for format, got {:?}",
            "alias.check 的 format 只接受 text 或 json，得到 {:?}",
            other
        )),
    }
}

/// `check format=json` 的返回体：扫描诊断，供编辑器直接映射到问题面板。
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

/// 扫描并输出报告；`json` 为真输出 JSON，否则文本。
/// 两种形态都按有没有问题决定退出码（干净 0，有问题 1），`json` 不是例外。
fn report(json: bool, layout: &PathLayout, dir: &Path) -> Result<i32, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let vars = build_builtin_table(&layout.root_dir, &cwd);
    let report = resolve::check_dirs(&[dir.to_path_buf()], &vars);
    // 两种形态都是 CI 的判决：有问题就退 1，`json` 不是例外
    let code = if report.is_clean() { 0 } else { 1 };

    if json {
        let response = CheckResponse {
            scanned: report.scanned,
            errors: report.error_count(),
            warnings: report.warning_count(),
            items: report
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

    write_stdout(format_report(&report).as_bytes())?;
    Ok(code)
}

fn format_report(report: &DiagnosticReport) -> String {
    let mut output = String::new();

    if report.is_clean() {
        output.push_str(&trf!(
            "Scanned {}; {}\n",
            "已扫描 {}；{}\n",
            files_phrase(report.scanned),
            tr!("no problems.", "没有问题。")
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

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn call(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed = crate::object::params::parse("cli.alias.check", PARAMS, &args(values))?;
        run(&parsed, layout)
    }

    #[test]
    fn format_defaults_to_text_and_accepts_only_text_or_json() {
        let parsed = crate::object::params::parse("cli.alias.check", PARAMS, &args(&[])).unwrap();
        assert_eq!(parsed.get("path"), None);
        assert_eq!(parsed.value("format"), "text");
        let parsed =
            crate::object::params::parse("cli.alias.check", PARAMS, &args(&["format=json"]))
                .unwrap();
        assert_eq!(parsed.value("format"), "json");

        let parsed =
            crate::object::params::parse("cli.alias.check", PARAMS, &args(&["/tmp", "json"]))
                .unwrap();
        assert_eq!(parsed.get("path"), Some("/tmp"));
        assert_eq!(parsed.value("format"), "json");

        assert!(!parse_format("text").unwrap());
        assert!(parse_format("json").unwrap());
        assert_eq!(
            parse_format("yaml").unwrap_err(),
            "alias.check takes text or json for format, got \"yaml\""
        );
        assert_eq!(
            parse_format("-h").unwrap_err(),
            "alias.check takes text or json for format, got \"-h\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        let error = crate::object::params::parse(
            "cli.alias.check",
            PARAMS,
            &args(&["/tmp", "json", "extra"]),
        )
        .err()
        .unwrap();
        assert_eq!(
            error,
            "cli.alias.check takes at most 2 arguments (path, format), got extra \"extra\""
        );
    }

    #[test]
    fn text_and_json_modes_succeed_on_a_clean_layout() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));

        assert!(matches!(call(&[], &layout), Ok(Outcome::Done)));
        assert!(matches!(call(&["format=json"], &layout), Ok(Outcome::Done)));
        let dir = temp.path().to_string_lossy().into_owned();
        assert!(matches!(call(&[&dir, "json"], &layout), Ok(Outcome::Done)));
    }

    #[test]
    fn defaults_to_the_alias_base_directory() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("base");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("bad.byk.json"), r#"{"x": {"--cmd": 42}}"#).unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), base.clone());

        assert!(matches!(call(&[], &layout), Ok(Outcome::Exit(1))));

        // 问题只影响 base；显式检查另一个干净目录时退出 0。
        let clean = temp.path().join("clean");
        std::fs::create_dir_all(&clean).unwrap();
        assert!(matches!(
            call(&[clean.to_str().unwrap()], &layout),
            Ok(Outcome::Done)
        ));
    }

    #[test]
    fn explicit_directory_and_file_targets_are_checked() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        let other = temp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let bad = other.join("bad.byk.json");
        std::fs::write(&bad, r#"{"x": {"--cmd": 42}}"#).unwrap();

        assert!(matches!(
            call(&[other.to_str().unwrap()], &layout),
            Ok(Outcome::Exit(1))
        ));
        assert!(matches!(
            call(&[other.to_str().unwrap(), "format=json"], &layout),
            Ok(Outcome::Exit(1))
        ));
        // 与 alias.paths 一致：传文件时检查它所在目录。
        assert!(matches!(
            call(&[bad.to_str().unwrap()], &layout),
            Ok(Outcome::Exit(1))
        ));
    }

    #[test]
    fn invalid_paths_are_reported_before_scanning() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));

        assert_eq!(
            call(&[""], &layout).err().unwrap(),
            "path must not be empty"
        );
        let missing = temp.path().join("missing");
        assert_eq!(
            call(&[missing.to_str().unwrap()], &layout).err().unwrap(),
            format!("path not found: {}", missing.display())
        );

        let file = temp.path().join("notes.txt");
        std::fs::write(&file, "x").unwrap();
        // 普通文件取父目录（即 temp），不会把文件当目录扫描。
        assert!(call(&[file.to_str().unwrap()], &layout).is_ok());
    }

    fn loaded(scanned: usize, items: Vec<Diagnostic>) -> DiagnosticReport {
        DiagnosticReport { scanned, items }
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
    fn report_returns_exit_code_for_clean_layout() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        assert_eq!(report(false, &layout, &layout.alias_dir()).unwrap(), 0);
    }
}
