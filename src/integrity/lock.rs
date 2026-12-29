//! `cli.hash` 的生成、更新、删除与校验，作用于全局别名目录。
//!
//! 锁文件存在即锁、不存在即未锁；这里只负责状态读写与提示输出，
//! 参数解析、帮助与确认文案在对象层。

use std::fs;
use std::io;
use std::path::Path;

use crate::i18n::{tr, trf};
use crate::integrity::{self, report};
use crate::prompt;
use crate::prompt::Confirmation;
use crate::utils::json;
use crate::utils::path::display_path;

/// 非终端确认提示的跳过方式，对应 `cli.hash.*` 的 `yes` 参数。
const SKIP_HINT: (&str, &str) = ("pass true for yes", "yes 传 true");
const LOCK_COMMAND: &str = "byk cli.hash.lock";
const UPDATE_COMMAND: &str = "byk cli.hash.update";
const REMOVE_COMMAND: &str = "byk cli.hash.remove";

/// 创建锁文件；目录里必须有别名文件，已有锁文件时报错。
pub(crate) fn lock(dir: &Path) -> Result<(), String> {
    let path = integrity::lock_path(dir);
    match fs::symlink_metadata(&path) {
        Ok(_) => {
            return Err(trf!(
                "Lock file already exists: {}\nHint: run `{}` to rebuild it, or `{}` to delete it.",
                "锁文件已存在：{}\n提示：运行 `{}` 重建它，或运行 `{}` 删除它。",
                display_path(&path),
                UPDATE_COMMAND,
                REMOVE_COMMAND
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(trf!(
                "Failed to inspect {}: {}",
                "检查 {} 失败：{}",
                path.display(),
                error
            ));
        }
    }

    if !integrity::has_alias_files(dir) {
        return Err(trf!(
            "No alias files to lock in {}\nHint: create an alias file first.",
            "目录中没有可锁定的别名文件：{}\n提示：先创建一个别名文件。",
            display_path(dir)
        ));
    }

    write_lock(dir)?;
    eprintln!(
        "{}",
        trf!("Lock created: {}", "已创建哈希锁：{}", display_path(&path))
    );
    Ok(())
}

/// 按当前文件整体重建锁文件；要求已有锁，旧锁文件非法也允许覆盖修复。
pub(crate) fn update(yes: bool, dir: &Path) -> Result<(), String> {
    let path = integrity::lock_path(dir);
    match fs::symlink_metadata(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(trf!(
                "No lock file to update: {}\nHint: run `{}` to create one.",
                "没有可更新的锁文件：{}\n提示：运行 `{}` 创建它。",
                display_path(&path),
                LOCK_COMMAND
            ));
        }
        Err(error) => {
            return Err(trf!(
                "Failed to inspect {}: {}",
                "检查 {} 失败：{}",
                path.display(),
                error
            ));
        }
    }

    if !integrity::has_alias_files(dir) {
        return Err(trf!(
            "No alias files to lock in {}\nHint: run `{}` to delete the lock file.",
            "目录中没有可锁定的别名文件：{}\n提示：运行 `{}` 删除锁文件。",
            display_path(dir),
            REMOVE_COMMAND
        ));
    }

    if !yes {
        let note = tr!(
            "(existing lock contents are discarded; current files become the new baseline)",
            "（现有锁文件内容会被丢弃；当前文件成为新的基线）"
        );
        if !confirm_action(
            &path,
            "update",
            "update",
            tr!(
                "Rebuild the lock file from the current files?",
                "按当前文件重建锁文件？"
            ),
            note,
        )? {
            return Ok(());
        }
    }

    write_lock(dir)?;
    eprintln!(
        "{}",
        trf!("Lock updated: {}", "已更新哈希锁：{}", display_path(&path))
    );
    Ok(())
}

/// 删除锁文件；没有锁文件时只提示，不算错误。
pub(crate) fn remove(yes: bool, dir: &Path) -> Result<(), String> {
    let path = integrity::lock_path(dir);
    match fs::symlink_metadata(&path) {
        Ok(_) => {
            if !yes {
                let note = tr!(
                    "(alias execution will no longer be verified; the lock file will be deleted)",
                    "（别名执行将不再校验；锁文件会被删除）"
                );
                if !confirm_action(
                    &path,
                    "remove",
                    "remove",
                    tr!("Remove the lock file?", "删除锁文件？"),
                    note,
                )? {
                    return Ok(());
                }
            }
            remove_lock_file(&path)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!(
                "{}",
                trf!(
                    "No lock file to remove: {}",
                    "没有可删除的锁文件：{}",
                    display_path(&path)
                )
            );
            Ok(())
        }
        Err(error) => Err(trf!(
            "Failed to inspect {}: {}",
            "检查 {} 失败：{}",
            path.display(),
            error
        )),
    }
}

/// 校验并返回报告文本与退出码。
pub(crate) fn verify(dir: &Path) -> (String, i32) {
    report::verify_report(&integrity::check_dir(dir), dir)
}

fn write_lock(dir: &Path) -> Result<(), String> {
    let (_, bytes) = integrity::snapshot_bytes(dir, integrity::now_unix())?;
    let text = String::from_utf8(bytes)
        .map_err(|e| trf!("Failed to render lock file: {}", "生成锁文件失败：{}", e))?;
    json::write_text_atomic(&integrity::lock_path(dir), &text)
}

/// 交互确认：只有终端里接受确认词才继续；非终端须显式跳过确认。
fn confirm_action(
    path: &Path,
    tty_verb: &str,
    token: &str,
    title: &str,
    note: &str,
) -> Result<bool, String> {
    prompt::require_tty_with_hint(path, tty_verb, SKIP_HINT)?;
    match prompt::confirm_word(path, token, title, Some(note))? {
        Confirmation::Confirmed => Ok(true),
        Confirmation::Cancelled => {
            eprintln!("{}", tr!("Cancelled.", "已取消。"));
            Ok(false)
        }
        Confirmation::Mismatch => {
            eprintln!(
                "{}",
                tr!(
                    "Confirmation does not match. Cancelled.",
                    "确认内容不匹配，已取消。"
                )
            );
            Ok(false)
        }
    }
}

fn remove_lock_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => {
            eprintln!("{}", trf!("Removed {}", "已移除 {}", display_path(path)));
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!(
                "{}",
                trf!(
                    "No lock file to remove: {}",
                    "没有可删除的锁文件：{}",
                    display_path(path)
                )
            );
            Ok(())
        }
        Err(error) => Err(trf!(
            "Failed to remove {}: {}",
            "删除 {} 失败：{}",
            path.display(),
            error
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("alias");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("ops.byk.json"), r#"{"build":"echo hi"}"#).unwrap();
        (temp, dir)
    }

    #[test]
    fn lock_creates_file_and_remove_deletes_it() {
        let (_temp, dir) = fixture();
        let path = integrity::lock_path(&dir);

        lock(&dir).unwrap();
        assert!(path.exists());
        let (text, code) = verify(&dir);
        assert_eq!(code, 0, "{text}");

        remove(true, &dir).unwrap();
        assert!(!path.exists());
        let (text, code) = verify(&dir);
        assert_eq!(code, 0);
        assert_eq!(text, "Hash: unlocked\n");
    }

    #[test]
    fn lock_refuses_existing_file_and_empty_directory() {
        let (_temp, dir) = fixture();
        lock(&dir).unwrap();
        let error = lock(&dir).unwrap_err();
        assert!(error.contains("already exists"), "{error}");
        assert!(error.contains("cli.hash.update"), "{error}");
        assert!(error.contains("cli.hash.remove"), "{error}");

        let temp = tempfile::tempdir().unwrap();
        let empty = temp.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join("notes.txt"), "hi").unwrap();
        let error = lock(&empty).unwrap_err();
        assert!(error.contains("No alias files to lock"), "{error}");
        assert!(!integrity::lock_path(&empty).exists());
    }

    #[test]
    fn update_requires_lock_and_confirmation_and_repairs_invalid_file() {
        let (_temp, dir) = fixture();
        let error = update(true, &dir).unwrap_err();
        assert!(error.contains("No lock file to update"), "{error}");

        lock(&dir).unwrap();
        fs::write(integrity::lock_path(&dir), "{bad").unwrap();

        let error = prompt::test_support::with_non_tty(|| update(false, &dir)).unwrap_err();
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
        assert_eq!(
            fs::read_to_string(integrity::lock_path(&dir)).unwrap(),
            "{bad"
        );

        update(true, &dir).unwrap();
        let (text, code) = verify(&dir);
        assert_eq!(code, 0, "{text}");
    }

    #[test]
    fn update_refuses_empty_directory_and_keeps_lock() {
        let (_temp, dir) = fixture();
        lock(&dir).unwrap();
        fs::remove_file(dir.join("ops.byk.json")).unwrap();

        let error = update(true, &dir).unwrap_err();
        assert!(error.contains("No alias files to lock"), "{error}");
        assert!(error.contains("cli.hash.remove"), "{error}");
        assert!(integrity::lock_path(&dir).exists());
        remove(true, &dir).unwrap();
        assert!(!integrity::lock_path(&dir).exists());
    }

    #[test]
    fn remove_requires_confirmation_and_absent_is_ok() {
        let (_temp, dir) = fixture();
        remove(true, &dir).unwrap();

        lock(&dir).unwrap();
        let error = prompt::test_support::with_non_tty(|| remove(false, &dir)).unwrap_err();
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
        assert!(integrity::lock_path(&dir).exists());

        remove(true, &dir).unwrap();
        assert!(!integrity::lock_path(&dir).exists());
    }

    #[test]
    fn verify_reports_unlocked_and_locked_states() {
        let (_temp, dir) = fixture();
        let (text, code) = verify(&dir);
        assert_eq!(code, 0);
        assert_eq!(text, "Hash: unlocked\n");

        lock(&dir).unwrap();
        let (text, code) = verify(&dir);
        assert_eq!(code, 0);
        assert!(text.contains("Hash: "));
        assert!(text.contains("Files:"));
        assert!(text.contains(".byk-lock"));
    }
}
