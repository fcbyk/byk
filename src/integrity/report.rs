//! 完整性锁的展示文案：`-h` 的 Lock 行与 `lock verify` 的报告。

use colored::Colorize;

use crate::model::PathLayout;
use crate::utils::path::display_path;

use super::{
    CheckResult, Diff, FileRecord, LockFileFailure, ScopeCheck, Verified, check_full,
    format_local_timestamp,
};

const HASH_PREFIX_LEN: usize = 20;

fn short(hash: &str) -> &str {
    let end = hash.len().min(HASH_PREFIX_LEN);
    &hash[..end]
}

/// 主帮助页的 `Lock:` 行；关闭时不算任何哈希，锁文件校验失败时短路。
///
/// 标签与 `Usage:` 同为绿色粗体，哈希与时间保持普通颜色；只有冲突提示标黄。
pub(crate) fn lock_line(layout: &PathLayout) -> String {
    let label = "Lock:".green().bold();
    match check_full(layout) {
        CheckResult::Off => format!("{label} undo"),
        CheckResult::LockFileFailed(_) => {
            format!("{label} {}", "The lock file verification failed.".yellow())
        }
        CheckResult::Verified(verified) if verified.consistent => {
            let total = verified
                .current_total
                .as_deref()
                .unwrap_or(&verified.lock.total);
            format!(
                "{label} {} ({})",
                short(total),
                format_local_timestamp(verified.lock.generated_at)
            )
        }
        CheckResult::Verified(verified) => match verified.current_total.as_deref() {
            Some(total) => format!("{label} {} {}", short(total), "(hash conflict)".yellow()),
            None => format!("{label} {}", "(hash conflict)".yellow()),
        },
    }
}

fn lock_failure_text(failure: &LockFileFailure) -> String {
    let mut lines = vec![format!(
        "Lock file verification failed: {}",
        display_path(&failure.path)
    )];
    lines.push(format!("Reason: {}", failure.reason));
    if let Some(expected) = &failure.expected {
        lines.push(format!("Expected: {expected}"));
        lines.push(format!(
            "Actual: {}",
            failure.actual.as_deref().unwrap_or("missing")
        ));
    }
    lines.push("Hint: run `byk -c lock refresh` to rebuild it, or `byk -c lock off`.".to_string());
    lines.join("\n")
}

fn diff_section(title: &str, items: &[String]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut section = format!("{title}:");
    for item in items {
        section.push_str(&format!("\n  - {item}"));
    }
    Some(section)
}

fn diff_text(diff: &Diff) -> String {
    let mut sections = Vec::new();
    if let Some(section) = diff_section("Modified", &diff.modified) {
        sections.push(section);
    }
    if let Some(section) = diff_section("Deleted", &diff.deleted) {
        sections.push(section);
    }
    if let Some(section) = diff_section("Added", &diff.added) {
        sections.push(section);
    }
    if diff.config_changed {
        let mut section = "Config:\n  - domains".to_string();
        if let Some(error) = &diff.config_error {
            section.push_str(&format!(" ({error})"));
        }
        sections.push(section);
    }
    if sections.is_empty() && diff.total_mismatch {
        sections.push("Total:\n  - hash mismatch".to_string());
    }
    sections.join("\n\n")
}

fn verified_info(verified: &Verified) -> String {
    let mut output = String::new();
    output.push_str(&format!("Lock: {}\n", verified.lock.total));
    output.push_str(&format!(
        "Time: {}\n",
        format_local_timestamp(verified.lock.generated_at)
    ));
    output.push_str(&format!(
        "Lock file: {} (matches byk.config.json)\n",
        verified.lock_file_hash
    ));
    output.push_str(&format!("Config: {}\n", verified.lock.config));
    output.push_str("Domains:\n");
    for (domain, files) in &verified.lock.domains {
        if files.is_empty() {
            output.push_str(&format!("  {domain}: (no files)\n"));
            continue;
        }
        output.push_str(&format!("  {domain}:\n"));
        for (filename, record) in files {
            match record {
                FileRecord::Hash(hash) => {
                    output.push_str(&format!("    {filename}  {hash}\n"));
                }
                FileRecord::Link {
                    file,
                    target,
                    target_hash,
                } => {
                    output.push_str(&format!(
                        "    {filename}  {file} -> {target} ({target_hash})\n"
                    ));
                }
            }
        }
    }
    output
}

fn verified_conflict(verified: &Verified) -> String {
    let mut output = String::from("Integrity verification failed!\n\n");
    let differences = diff_text(&verified.diff);
    if !differences.is_empty() {
        output.push_str(&differences);
        output.push_str("\n\n");
    }
    output.push_str(&format!("Expected total: {}\n", verified.lock.total));
    output.push_str(&format!(
        "Current total: {}\n",
        verified.current_total.as_deref().unwrap_or("unavailable")
    ));
    output.push_str(&format!(
        "Generated: {}\n",
        format_local_timestamp(verified.lock.generated_at)
    ));
    output
}

/// 全局合并空间路由被拦截时输出给 stderr 的整块文案；通过时返回 `None`。
pub(crate) fn route_block(result: &CheckResult) -> Option<String> {
    match result {
        CheckResult::Off => None,
        CheckResult::LockFileFailed(failure) => Some(format!(
            "{}\n\nExecution aborted.",
            lock_failure_text(failure)
        )),
        CheckResult::Verified(verified) if verified.consistent => None,
        CheckResult::Verified(verified) => {
            let mut output = String::from("Integrity verification failed!\n");
            let differences = diff_text(&verified.diff);
            if !differences.is_empty() {
                output.push('\n');
                output.push_str(&differences);
                output.push('\n');
            }
            output.push_str("\nExecution aborted.");
            Some(output)
        }
    }
}

/// `--scope` 非 `work` 路由被拦截时的短文案；通过时返回 `None`。
pub(crate) fn scope_block(result: &ScopeCheck) -> Option<String> {
    match result {
        ScopeCheck::Allowed => None,
        ScopeCheck::LockFileFailed(failure) => Some(format!(
            "{}\n\nExecution aborted.",
            lock_failure_text(failure)
        )),
        ScopeCheck::NotRecorded { label } => Some(format!(
            "Integrity check failed for {label}: not recorded in the lock file\nHint: run `byk -c lock refresh` to record it, or `byk -c lock off` to execute without the lock.\n\nExecution aborted."
        )),
        ScopeCheck::Mismatch { label, reason } => Some(format!(
            "Integrity check failed for {label}: {}\nHint: run `byk -c lock refresh` if this change is expected, or `byk -c lock off`.\n\nExecution aborted.",
            reason.as_deref().unwrap_or("hash mismatch")
        )),
    }
}

/// `byk -c lock verify` 的输出与退出码。
pub(crate) fn verify_report(result: &CheckResult) -> (String, i32) {
    match result {
        CheckResult::Off => ("Lock: undo\n".to_string(), 0),
        CheckResult::LockFileFailed(failure) => (format!("{}\n", lock_failure_text(failure)), 1),
        CheckResult::Verified(verified) if verified.consistent => (verified_info(verified), 0),
        CheckResult::Verified(verified) => (verified_conflict(verified), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::new();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == 0x1b {
                index += 1;
                if index < bytes.len() && bytes[index] == b'[' {
                    index += 1;
                    while index < bytes.len() {
                        let byte = bytes[index];
                        index += 1;
                        if byte.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                let rest = &text[index..];
                let ch = rest.chars().next().unwrap();
                out.push(ch);
                index += ch.len_utf8();
            }
        }
        out
    }

    #[test]
    fn lock_line_is_plain_by_default() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        assert_eq!(strip_ansi(&lock_line(&layout)), "Lock: undo");
    }
}
