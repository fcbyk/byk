//! 完整性哈希锁的展示文案：`-h` 的 Hash 行与 `hash verify` 的报告。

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

/// 主帮助页的 `Hash:` 行；关闭时不算任何哈希，锁文件校验失败时短路。
///
/// 标签与 `Usage:` 同为绿色粗体，哈希与时间保持普通颜色；只有冲突提示标黄。
pub(crate) fn hash_line(layout: &PathLayout) -> String {
    let label = "Hash:".green().bold();
    match check_full(layout) {
        CheckResult::Off => format!("{label} unlocked"),
        CheckResult::LockFileFailed(_) => format!("{label} {}", "verification failed".yellow()),
        CheckResult::Verified(verified) if verified.consistent => {
            let total = verified
                .current_total
                .as_deref()
                .unwrap_or(&verified.lock.total);
            format!(
                "{label} locked {} ({})",
                short(total),
                format_local_timestamp(verified.lock.generated_at)
            )
        }
        CheckResult::Verified(verified) => match verified.current_total.as_deref() {
            Some(total) => format!("{label} locked {} {}", short(total), "(conflict)".yellow()),
            None => format!("{label} locked {}", "(conflict)".yellow()),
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
    lines.push(
        "Hint: run `byk -c hash lock --new` to rebuild it, or `byk -c hash unlock`.".to_string(),
    );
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
    output.push_str(&format!("Hash: {}\n", verified.lock.total));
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
    output.push_str(
        "Hint: run `byk -c hash lock --new` to accept the current files, or `byk -c hash unlock` (confirmation required) to disable the lock.\n",
    );
    output
}

fn diff_summary(diff: &Diff) -> String {
    let mut parts = Vec::new();
    if !diff.modified.is_empty() {
        parts.push(format!("{} modified", diff.modified.len()));
    }
    if !diff.deleted.is_empty() {
        parts.push(format!("{} deleted", diff.deleted.len()));
    }
    if !diff.added.is_empty() {
        parts.push(format!("{} added", diff.added.len()));
    }
    if diff.config_changed {
        parts.push("domain config changed".to_string());
    }
    if parts.is_empty() && diff.total_mismatch {
        parts.push("total hash mismatch".to_string());
    }
    if parts.is_empty() {
        "unknown mismatch".to_string()
    } else {
        parts.join(", ")
    }
}

const DETAIL_AND_RECOVERY: &str = "Run `byk -c hash verify` for full details.";
const LEGITIMATE_HINT: &str = "run `byk -c hash lock --new` to accept the current files";
const DISABLE_HINT: &str = "to disable the lock, run `byk -c hash unlock` (confirmation required; disable only after verifying the changes are legitimate)";

fn lock_file_failure_block() -> String {
    format!(
        "Alias execution blocked: integrity lock verification failed.\n\n\
The lock file is missing or was modified; it may have been tampered with or changed by another program.\n\n\
{DETAIL_AND_RECOVERY}\n\
If the lock file is missing or invalid, run `byk -c hash lock --new` to rebuild it from current files (confirmation required).\n\
If it was modified and you accept the current files, run `byk -c hash lock --new` to rebuild it.\n\
To disable the lock, run `byk -c hash unlock` (confirmation required; disable only after verifying the changes are legitimate).\n\n\
Execution aborted."
    )
}

/// 全局合并空间路由被拦截时的简洁文案；完整差异交给 `byk -c hash verify`。
pub(crate) fn route_block(result: &CheckResult) -> Option<String> {
    match result {
        CheckResult::Off => None,
        CheckResult::LockFileFailed(_) => Some(lock_file_failure_block()),
        CheckResult::Verified(verified) if verified.consistent => None,
        CheckResult::Verified(verified) => Some(format!(
            "Alias execution blocked: integrity verification failed.\n\n\
Protected alias files or domain config changed since the lock was enabled.\n\
They may have been modified or tampered with by another program.\n\
Detected changes: {}.\n\n\
{DETAIL_AND_RECOVERY}\n\
If the changes are legitimate, {LEGITIMATE_HINT}.\n\
To disable the lock, {DISABLE_HINT}.\n\n\
Execution aborted.",
            diff_summary(&verified.diff)
        )),
    }
}

/// `--scope` 非 `work` 路由被拦截时的简洁文案；完整差异交给 `byk -c hash verify`。
pub(crate) fn scope_block(result: &ScopeCheck) -> Option<String> {
    match result {
        ScopeCheck::Allowed => None,
        ScopeCheck::LockFileFailed => Some(lock_file_failure_block()),
        ScopeCheck::NotRecorded { label } => Some(format!(
            "Alias execution blocked: {label} is not recorded in the lock file.\n\n\
{DETAIL_AND_RECOVERY}\n\
If this file is legitimate, {LEGITIMATE_HINT}.\n\
To disable the lock, {DISABLE_HINT}.\n\n\
Execution aborted."
        )),
        ScopeCheck::Mismatch { label, reason } => Some(format!(
            "Alias execution blocked: {label} failed the integrity check ({}).\n\
The file may have been modified or tampered with since the lock was enabled by another program.\n\n\
{DETAIL_AND_RECOVERY}\n\
If the change is legitimate, {LEGITIMATE_HINT}.\n\
To disable the lock, {DISABLE_HINT}.\n\n\
Execution aborted.",
            reason.as_deref().unwrap_or("hash mismatch")
        )),
    }
}

/// `byk -c hash verify` 的输出与退出码。
pub(crate) fn verify_report(result: &CheckResult) -> (String, i32) {
    match result {
        CheckResult::Off => ("Hash: unlocked\n".to_string(), 0),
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
    fn hash_line_is_plain_by_default() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        assert_eq!(strip_ansi(&hash_line(&layout)), "Hash: unlocked");
    }
}
