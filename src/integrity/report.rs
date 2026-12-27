//! 完整性哈希锁的展示文案：`-h` 的 Hash 行与 `hash verify` 的报告。

use colored::Colorize;

use crate::i18n::{tr, trf};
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
    let label = tr!("Hash:", "哈希:").green().bold();
    match check_full(layout) {
        CheckResult::Off => format!("{} {}", label, tr!("unlocked", "未锁定")),
        CheckResult::LockFileFailed(_) => format!(
            "{} {}",
            label,
            tr!("verification failed", "校验失败").yellow()
        ),
        CheckResult::Verified(verified) if verified.consistent => {
            let total = verified
                .current_total
                .as_deref()
                .unwrap_or(&verified.lock.total);
            trf!(
                "{} {} {} ({})",
                "{} {} {}（{}）",
                label,
                tr!("locked", "已锁定"),
                short(total),
                format_local_timestamp(verified.lock.generated_at)
            )
        }
        CheckResult::Verified(verified) => {
            let conflict = tr!("(conflict)", "（冲突）").yellow();
            match verified.current_total.as_deref() {
                Some(total) => format!(
                    "{} {} {} {}",
                    label,
                    tr!("locked", "已锁定"),
                    short(total),
                    conflict
                ),
                None => format!("{} {} {}", label, tr!("locked", "已锁定"), conflict),
            }
        }
    }
}

fn lock_failure_text(failure: &LockFileFailure) -> String {
    let mut lines = vec![trf!(
        "Lock file verification failed: {}",
        "锁文件校验失败：{}",
        display_path(&failure.path)
    )];
    lines.push(trf!("Reason: {}", "原因: {}", failure.reason));
    if let Some(expected) = &failure.expected {
        lines.push(trf!("Expected: {}", "期望: {}", expected));
        lines.push(trf!(
            "Actual: {}",
            "实际: {}",
            failure
                .actual
                .as_deref()
                .unwrap_or_else(|| tr!("missing", "缺失"))
        ));
    }
    lines.push(
        tr!(
            "Hint: run `byk cli.hash.lock rebuild` to rebuild it, or `byk cli.hash.unlock`.",
            "提示：运行 `byk cli.hash.lock rebuild` 重建锁文件，或运行 `byk cli.hash.unlock` 解锁。"
        )
        .to_string(),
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
    if let Some(section) = diff_section(tr!("Modified", "已修改"), &diff.modified) {
        sections.push(section);
    }
    if let Some(section) = diff_section(tr!("Deleted", "已删除"), &diff.deleted) {
        sections.push(section);
    }
    if let Some(section) = diff_section(tr!("Added", "已新增"), &diff.added) {
        sections.push(section);
    }
    if diff.config_changed {
        let mut section = tr!("Config:\n  - domains", "配置:\n  - domains").to_string();
        if let Some(error) = &diff.config_error {
            section.push_str(&trf!(" ({})", "（{}）", error));
        }
        sections.push(section);
    }
    if sections.is_empty() && diff.total_mismatch {
        sections.push(tr!("Total:\n  - hash mismatch", "总计:\n  - 哈希不匹配").to_string());
    }
    sections.join("\n\n")
}

fn verified_info(verified: &Verified) -> String {
    let mut output = String::new();
    output.push_str(&trf!("Hash: {}\n", "哈希: {}\n", verified.lock.total));
    output.push_str(&trf!(
        "Time: {}\n",
        "时间: {}\n",
        format_local_timestamp(verified.lock.generated_at)
    ));
    output.push_str(&trf!(
        "Lock file: {} (matches byk.config.json)\n",
        "锁文件: {}（与 byk.config.json 匹配）\n",
        verified.lock_file_hash
    ));
    output.push_str(&trf!("Config: {}\n", "配置: {}\n", verified.lock.config));
    output.push_str(tr!("Domains:\n", "域:\n"));
    for (domain, files) in &verified.lock.domains {
        if files.is_empty() {
            output.push_str(&trf!("  {}: (no files)\n", "  {}: （无文件）\n", domain));
            continue;
        }
        output.push_str(&format!("  {}:\n", domain));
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
    let mut output = tr!("Integrity verification failed!\n\n", "完整性校验失败！\n\n").to_string();
    let differences = diff_text(&verified.diff);
    if !differences.is_empty() {
        output.push_str(&differences);
        output.push_str("\n\n");
    }
    output.push_str(&trf!(
        "Expected total: {}\n",
        "期望总计: {}\n",
        verified.lock.total
    ));
    output.push_str(&trf!(
        "Current total: {}\n",
        "当前总计: {}\n",
        verified
            .current_total
            .as_deref()
            .unwrap_or_else(|| tr!("unavailable", "不可用"))
    ));
    output.push_str(&trf!(
        "Generated: {}\n",
        "生成时间: {}\n",
        format_local_timestamp(verified.lock.generated_at)
    ));
    output.push_str(tr!(
        "Hint: run `byk cli.hash.lock rebuild` to accept the current files, or `byk cli.hash.unlock` (confirmation required) to disable the lock.\n",
        "提示：运行 `byk cli.hash.lock rebuild` 接受当前文件，或运行 `byk cli.hash.unlock`（需要确认）关闭哈希锁。\n"
    ));
    output
}

fn diff_summary(diff: &Diff) -> String {
    let mut parts = Vec::new();
    if !diff.modified.is_empty() {
        parts.push(trf!("{} modified", "{} 个已修改", diff.modified.len()));
    }
    if !diff.deleted.is_empty() {
        parts.push(trf!("{} deleted", "{} 个已删除", diff.deleted.len()));
    }
    if !diff.added.is_empty() {
        parts.push(trf!("{} added", "{} 个已新增", diff.added.len()));
    }
    if diff.config_changed {
        parts.push(tr!("domain config changed", "域配置已变更").to_string());
    }
    if parts.is_empty() && diff.total_mismatch {
        parts.push(tr!("total hash mismatch", "总哈希不匹配").to_string());
    }
    if parts.is_empty() {
        tr!("unknown mismatch", "未知差异").to_string()
    } else {
        parts.join(", ")
    }
}

fn verify_hint() -> &'static str {
    tr!(
        "Run `byk cli.hash.verify` for details.",
        "运行 `byk cli.hash.verify` 查看详情。"
    )
}

fn disable_hint() -> &'static str {
    tr!(
        "To disable the lock, run `byk cli.hash.unlock`.",
        "要关闭哈希锁，运行 `byk cli.hash.unlock`。"
    )
}

/// 拦截页只有五行：黄色粗体的结论、一句原因、三条恢复入口。
fn block(first: &str, detail: &str, accept_hint: &str) -> String {
    format!(
        "{}\n{detail}\n\n{}\n{accept_hint}\n{}",
        first.yellow().bold(),
        verify_hint(),
        disable_hint()
    )
}

fn lock_file_failure_block() -> String {
    block(
        tr!(
            "Alias execution blocked: the lock file could not be verified.",
            "别名执行被拦截：锁文件校验失败。"
        ),
        tr!(
            "It may be missing, invalid, or changed by another program.",
            "它可能缺失、无效，或被其他程序改动过。"
        ),
        tr!(
            "If the lock file or the lock setting was changed legitimately, run `byk cli.hash.lock rebuild`.",
            "如果锁文件或锁设置的变更是合法的，运行 `byk cli.hash.lock rebuild`。"
        ),
    )
}

/// 全局合并空间路由被拦截时的简洁文案；完整差异交给 `byk cli.hash.verify`。
pub(crate) fn route_block(result: &CheckResult) -> Option<String> {
    match result {
        CheckResult::Off => None,
        CheckResult::LockFileFailed(_) => Some(lock_file_failure_block()),
        CheckResult::Verified(verified) if verified.consistent => None,
        CheckResult::Verified(verified) => Some(block(
            &trf!(
                "Alias execution blocked: protected files changed ({}).",
                "别名执行被拦截：受保护的文件有变更（{}）。",
                diff_summary(&verified.diff)
            ),
            tr!(
                "They may have been modified or tampered with by another program.",
                "它们可能被修改，或被其他程序篡改。"
            ),
            tr!(
                "If the changes are legitimate, run `byk cli.hash.lock rebuild`.",
                "如果这些变更是合法的，运行 `byk cli.hash.lock rebuild`。"
            ),
        )),
    }
}

/// `--scope` 非 `work` 路由被拦截时的简洁文案；完整差异交给 `byk cli.hash.verify`。
pub(crate) fn scope_block(result: &ScopeCheck) -> Option<String> {
    match result {
        ScopeCheck::Allowed => None,
        ScopeCheck::LockFileFailed => Some(lock_file_failure_block()),
        ScopeCheck::NotRecorded {
            label,
            path,
            domain_recorded,
        } => {
            let detail = if *domain_recorded {
                tr!(
                    "The file exists on disk, but the lock file has no record of it.",
                    "该文件在磁盘上存在，但锁文件中没有它的记录。"
                )
            } else {
                tr!(
                    "The file exists on disk, but neither the file nor its domain is recorded in the lock file.",
                    "该文件在磁盘上存在，但锁文件中既没有它的记录，也没有它所在域的记录。"
                )
            };
            Some(block(
                &trf!(
                    "Alias execution blocked: {} is not recorded in the lock file.",
                    "别名执行被拦截：{} 未记录在锁文件中。",
                    label
                ),
                &format!(
                    "{}\n{}",
                    trf!("Path: {}", "路径：{}", display_path(path)),
                    detail
                ),
                tr!(
                    "If this file is legitimate, run `byk cli.hash.lock rebuild`.",
                    "如果这个文件是合法的，运行 `byk cli.hash.lock rebuild`。"
                ),
            ))
        }
        ScopeCheck::Missing { label, path } => Some(block(
            &trf!(
                "Alias execution blocked: {} is missing from disk.",
                "别名执行被拦截：{} 在磁盘上已缺失。",
                label
            ),
            &format!(
                "{}\n{}",
                trf!("Path: {}", "路径：{}", display_path(path)),
                tr!(
                    "The file is recorded in the lock file but no longer exists on disk.",
                    "锁文件中有该文件的记录，但磁盘上已不存在。"
                )
            ),
            tr!(
                "If the file was deleted intentionally, run `byk cli.hash.lock rebuild`.",
                "如果这个文件是有意删除的，运行 `byk cli.hash.lock rebuild`。"
            ),
        )),
        ScopeCheck::Mismatch { label, reason } => {
            let detail = if reason.is_some() {
                tr!(
                    "The file or its link target cannot be read, or no longer matches its lock record.",
                    "该文件或其链接目标无法读取，或与锁文件中的记录不一致。"
                )
            } else {
                tr!(
                    "The file may have been modified or tampered with since the lock was enabled.",
                    "该文件可能在开启哈希锁后被修改或篡改。"
                )
            };
            Some(block(
                &trf!(
                    "Alias execution blocked: {} failed the integrity check ({}).",
                    "别名执行被拦截：{} 未通过完整性校验（{}）。",
                    label,
                    reason
                        .as_deref()
                        .unwrap_or_else(|| tr!("hash mismatch", "哈希不匹配"))
                ),
                detail,
                tr!(
                    "If the change is legitimate, run `byk cli.hash.lock rebuild`.",
                    "如果变更是合法的，运行 `byk cli.hash.lock rebuild`。"
                ),
            ))
        }
    }
}

/// `byk cli.hash.verify` 的输出与退出码。
pub(crate) fn verify_report(result: &CheckResult) -> (String, i32) {
    match result {
        CheckResult::Off => (tr!("Hash: unlocked\n", "哈希: 未锁定\n").to_string(), 0),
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

    #[test]
    fn scope_block_reports_file_state_without_guessing() {
        let path = std::path::PathBuf::from("/nonexistent/byk/alias/heyy.byk.json");

        let unrecorded = ScopeCheck::NotRecorded {
            label: "alias: heyy.byk.json".into(),
            path: path.clone(),
            domain_recorded: true,
        };
        let text = strip_ansi(&scope_block(&unrecorded).unwrap());
        assert!(
            text.contains("alias: heyy.byk.json is not recorded in the lock file."),
            "{text}"
        );
        assert!(
            text.contains("The file exists on disk, but the lock file has no record of it."),
            "{text}"
        );
        assert!(
            text.contains("Path: /nonexistent/byk/alias/heyy.byk.json"),
            "{text}"
        );
        assert!(!text.contains("added after the lock"), "{text}");

        let new_domain = ScopeCheck::NotRecorded {
            label: "extra: x.byk.json".into(),
            path: path.clone(),
            domain_recorded: false,
        };
        let text = strip_ansi(&scope_block(&new_domain).unwrap());
        assert!(
            text.contains("neither the file nor its domain is recorded in the lock file"),
            "{text}"
        );

        let missing = ScopeCheck::Missing {
            label: "alias: heyy.byk.json".into(),
            path,
        };
        let text = strip_ansi(&scope_block(&missing).unwrap());
        assert!(
            text.contains("alias: heyy.byk.json is missing from disk."),
            "{text}"
        );
        assert!(
            text.contains("The file is recorded in the lock file but no longer exists on disk."),
            "{text}"
        );
        assert!(!text.contains("not recorded"), "{text}");
        assert!(!text.contains("tampered"), "{text}");

        let lock_failed = scope_block(&ScopeCheck::LockFileFailed).unwrap();
        let text = strip_ansi(&lock_failed);
        assert!(
            text.contains("the lock file could not be verified."),
            "{text}"
        );
        assert!(
            text.contains("may be missing, invalid, or changed by another program"),
            "{text}"
        );

        let unreadable = ScopeCheck::Mismatch {
            label: "alias: heyy.byk.json".into(),
            reason: Some("cannot read file: permission denied".into()),
        };
        let text = strip_ansi(&scope_block(&unreadable).unwrap());
        assert!(
            text.contains("cannot be read, or no longer matches its lock record"),
            "{text}"
        );
        assert!(!text.contains("tampered"), "{text}");

        let hash_mismatch = ScopeCheck::Mismatch {
            label: "alias: heyy.byk.json".into(),
            reason: None,
        };
        let text = strip_ansi(&scope_block(&hash_mismatch).unwrap());
        assert!(
            text.contains("may have been modified or tampered with since the lock was enabled"),
            "{text}"
        );
    }
}
