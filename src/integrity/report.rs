//! 完整性哈希锁的展示文案：`-h` 的 Hash 行与 `hash verify` 的报告。

use std::path::Path;

use colored::Colorize;

use crate::i18n::{tr, trf};
use crate::utils::path::display_path;
use crate::utils::quote;

use super::{
    CheckResult, Diff, FileRecord, LockFileFailure, Verified, check_dir, format_local_timestamp,
    lock_path,
};

const HASH_PREFIX_LEN: usize = 20;

/// 主帮助页的 `ALIAS DIR:` 行只露短哈希；完整哈希留给 `hash status` / `hash verify`。
const DIR_HASH_PREFIX_LEN: usize = 7;

/// 提示里可直接复制的 hash 子命令：带上目标目录，`~` 前缀保持可展开。
pub(crate) fn command_hint(function: &str, dir: &Path) -> String {
    let shown = display_path(dir);
    let bare = shown
        .strip_prefix('~')
        .unwrap_or(&shown)
        .bytes()
        .all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'-' | b'_' | b'.' | b'/' | b':' | b'=' | b'@' | b'+' | b','
                )
        });
    let arg = if bare { shown } else { quote::quote(&shown) };
    format!("byk alias.hash.{function} {arg}")
}

fn short(hash: &str) -> &str {
    let end = hash.len().min(HASH_PREFIX_LEN);
    &hash[..end]
}

fn dir_short(hash: &str) -> &str {
    let end = hash.len().min(DIR_HASH_PREFIX_LEN);
    &hash[..end]
}

/// 主帮助页的 `ALIAS DIR:` 行：别名目录与哈希状态。
///
/// 标签走 i18n：英文 `ALIAS DIR:`，中文 `别名目录:`；状态词沿用 `hash_line` 的枚举，但不带时间戳。
pub(crate) fn dir_line(dir: &Path) -> String {
    let label = tr!("ALIAS DIR:", "别名目录:").green().bold();
    let status = match check_dir(dir) {
        CheckResult::Off => tr!("unlocked", "未锁定").to_string(),
        CheckResult::LockFileFailed(_) => {
            tr!("verification failed", "校验失败").yellow().to_string()
        }
        CheckResult::Verified(verified) if verified.consistent => {
            let total = verified
                .current_total
                .as_deref()
                .unwrap_or(&verified.lock.total);
            format!("{} {}", tr!("locked", "已锁定"), dir_short(total))
        }
        CheckResult::Verified(verified) => match verified.current_total.as_deref() {
            Some(total) => format!("{} {}", tr!("conflict", "冲突"), dir_short(total))
                .yellow()
                .to_string(),
            None => tr!("conflict", "冲突").yellow().to_string(),
        },
    };
    format!("{} {} ({})", label, display_path(dir), status)
}

/// 主帮助页的 `Hash:` 行；关闭时不算任何哈希，锁文件校验失败时短路。
///
/// 标签与 `Usage:` 同为绿色粗体，哈希与时间保持普通颜色；只有冲突提示标黄。
pub(crate) fn hash_line(dir: &Path) -> String {
    let label = tr!("Hash:", "哈希:").green().bold();
    match check_dir(dir) {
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

fn lock_failure_text(failure: &LockFileFailure, dir: &Path) -> String {
    let lines = [
        trf!(
            "Lock file verification failed: {}",
            "锁文件校验失败：{}",
            display_path(&failure.path)
        ),
        trf!("Reason: {}", "原因: {}", failure.reason),
        trf!(
            "Hint: run `{}` to rebuild it, or `{}` to delete it.",
            "提示：运行 `{}` 重建锁文件，或运行 `{}` 删除它。",
            command_hint("update", dir),
            command_hint("remove", dir)
        ),
    ];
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
    if sections.is_empty() && diff.total_mismatch {
        sections.push(tr!("Total:\n  - hash mismatch", "总计:\n  - 哈希不匹配").to_string());
    }
    sections.join("\n\n")
}

fn verified_info(verified: &Verified, dir: &Path) -> String {
    let mut output = String::new();
    output.push_str(&trf!("Hash: {}\n", "哈希: {}\n", verified.lock.total));
    output.push_str(&trf!(
        "Time: {}\n",
        "时间: {}\n",
        format_local_timestamp(verified.lock.generated_at)
    ));
    output.push_str(&trf!(
        "Lock file: {}\n",
        "锁文件: {}\n",
        display_path(&lock_path(dir))
    ));
    output.push_str(tr!("Files:\n", "文件:\n"));
    for (filename, record) in &verified.lock.files {
        match record {
            FileRecord::Hash(hash) => {
                output.push_str(&format!("  {filename}  {hash}\n"));
            }
            FileRecord::Link(link) => {
                output.push_str(&format!(
                    "  {filename}  {} -> {} ({})\n",
                    link.file, link.target, link.target_hash
                ));
            }
        }
    }
    output
}

fn verified_conflict(verified: &Verified, dir: &Path) -> String {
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
    output.push_str(&trf!(
        "Hint: run `{}` to accept the current files, or `{}` (confirmation required) to delete the lock.\n",
        "提示：运行 `{}` 接受当前文件，或运行 `{}`（需要确认）删除哈希锁。\n",
        command_hint("update", dir),
        command_hint("remove", dir)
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
    if parts.is_empty() && diff.total_mismatch {
        parts.push(tr!("total hash mismatch", "总哈希不匹配").to_string());
    }
    if parts.is_empty() {
        tr!("unknown mismatch", "未知差异").to_string()
    } else {
        parts.join(", ")
    }
}

fn verify_hint(dir: &Path) -> String {
    trf!(
        "Run `{}` for details.",
        "运行 `{}` 查看详情。",
        command_hint("verify", dir)
    )
}

fn remove_hint(dir: &Path) -> String {
    trf!(
        "To remove the lock, run `{}`.",
        "要移除哈希锁，运行 `{}`。",
        command_hint("remove", dir)
    )
}

/// 拦截页只有五行：黄色粗体的结论、一句原因、三条恢复入口。
fn block(dir: &Path, first: &str, detail: &str, accept_hint: &str) -> String {
    format!(
        "{}\n{detail}\n\n{}\n{accept_hint}\n{}",
        first.yellow().bold(),
        verify_hint(dir),
        remove_hint(dir)
    )
}

fn lock_file_failure_block(dir: &Path) -> String {
    block(
        dir,
        tr!(
            "Alias execution blocked: the lock file could not be verified.",
            "别名执行被拦截：锁文件校验失败。"
        ),
        tr!(
            "It may be invalid or changed by another program.",
            "它可能无效，或被其他程序改动过。"
        ),
        &trf!(
            "If the lock file was changed legitimately, run `{}`.",
            "如果锁文件的变更是合法的，运行 `{}`。",
            command_hint("update", dir)
        ),
    )
}

/// 别名执行入口被拦截时的简洁文案；完整差异交给 `byk alias.hash.verify`。
pub(crate) fn route_block(result: &CheckResult, dir: &Path) -> Option<String> {
    match result {
        CheckResult::Off => None,
        CheckResult::LockFileFailed(_) => Some(lock_file_failure_block(dir)),
        CheckResult::Verified(verified) if verified.consistent => None,
        CheckResult::Verified(verified) => Some(block(
            dir,
            &trf!(
                "Alias execution blocked: protected files changed ({}).",
                "别名执行被拦截：受保护的文件有变更（{}）。",
                diff_summary(&verified.diff)
            ),
            tr!(
                "They may have been modified or tampered with by another program.",
                "它们可能被修改，或被其他程序篡改。"
            ),
            &trf!(
                "If the changes are legitimate, run `{}`.",
                "如果这些变更是合法的，运行 `{}`。",
                command_hint("update", dir)
            ),
        )),
    }
}

/// `byk alias.hash.verify` 的输出与退出码。
pub(crate) fn verify_report(result: &CheckResult, dir: &Path) -> (String, i32) {
    match result {
        CheckResult::Off => (tr!("Hash: unlocked\n", "哈希: 未锁定\n").to_string(), 0),
        CheckResult::LockFileFailed(failure) => {
            (format!("{}\n", lock_failure_text(failure, dir)), 1)
        }
        CheckResult::Verified(verified) if verified.consistent => (verified_info(verified, dir), 0),
        CheckResult::Verified(verified) => (verified_conflict(verified, dir), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PathLayout;
    use std::fs;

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
        assert_eq!(
            strip_ansi(&hash_line(&layout.alias_dir())),
            "Hash: unlocked"
        );
    }

    #[test]
    fn hash_line_reflects_locked_and_conflict_states() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("alias");
        fs::create_dir_all(&dir).unwrap();
        let ops = dir.join("ops.byk.json");
        fs::write(&ops, r#"{"build":"echo hi"}"#).unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), dir.clone());
        let (_, bytes) = super::super::snapshot_bytes(&dir, 1_800_000_000).unwrap();
        fs::write(lock_path(&dir), bytes).unwrap();

        let locked = strip_ansi(&hash_line(&layout.alias_dir()));
        assert!(locked.starts_with("Hash: locked "), "{locked}");

        fs::write(&ops, r#"{"build":"echo changed"}"#).unwrap();
        let conflict = strip_ansi(&hash_line(&layout.alias_dir()));
        assert!(conflict.ends_with("(conflict)"), "{conflict}");
    }

    #[test]
    fn dir_line_shows_path_and_states_without_timestamp() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("alias");
        fs::create_dir_all(&dir).unwrap();
        let ops = dir.join("ops.byk.json");
        fs::write(&ops, r#"{"build":"echo hi"}"#).unwrap();

        let expected_path = display_path(&dir);
        assert_eq!(
            strip_ansi(&dir_line(&dir)),
            format!("ALIAS DIR: {expected_path} (unlocked)")
        );

        let (_, bytes) = super::super::snapshot_bytes(&dir, 1_800_000_000).unwrap();
        fs::write(lock_path(&dir), bytes).unwrap();
        let locked = strip_ansi(&dir_line(&dir));
        let prefix = format!("ALIAS DIR: {expected_path} (locked ");
        assert!(locked.starts_with(&prefix), "{locked}");
        let hash = locked[prefix.len()..].trim_end_matches(')');
        assert_eq!(hash.len(), DIR_HASH_PREFIX_LEN, "{locked}");
        assert!(hash.chars().all(|ch| ch.is_ascii_hexdigit()), "{locked}");

        fs::write(&ops, r#"{"build":"echo changed"}"#).unwrap();
        let conflict = strip_ansi(&dir_line(&dir));
        let prefix = format!("ALIAS DIR: {expected_path} (conflict ");
        assert!(conflict.starts_with(&prefix), "{conflict}");
        let hash = conflict[prefix.len()..].trim_end_matches(')');
        assert_eq!(hash.len(), DIR_HASH_PREFIX_LEN, "{conflict}");

        fs::write(lock_path(&dir), b"{not json").unwrap();
        assert_eq!(
            strip_ansi(&dir_line(&dir)),
            format!("ALIAS DIR: {expected_path} (verification failed)")
        );
    }

    #[test]
    fn block_messages_point_to_new_commands() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("proj");
        fs::create_dir_all(&dir).unwrap();
        let text = strip_ansi(&lock_file_failure_block(&dir));
        assert!(
            text.contains("the lock file could not be verified."),
            "{text}"
        );
        assert!(text.contains("byk alias.hash.verify"), "{text}");
        assert!(text.contains("byk alias.hash.update"), "{text}");
        assert!(text.contains("byk alias.hash.remove"), "{text}");
        assert!(text.contains(&display_path(&dir)), "{text}");
        assert!(!text.contains("rebuild"), "{text}");
        assert!(!text.contains("unlock"), "{text}");
    }

    #[test]
    fn command_hint_keeps_home_tilde_unquoted_and_quotes_spaces() {
        assert_eq!(
            command_hint("update", Path::new("/home/user/.byk/alias")),
            "byk alias.hash.update /home/user/.byk/alias"
        );
        assert_eq!(
            command_hint("remove", Path::new("/tmp/my dir")),
            "byk alias.hash.remove '/tmp/my dir'"
        );
    }
}
