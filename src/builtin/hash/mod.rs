//! 别名文件完整性哈希锁的开锁、关锁、重建与校验，供 `cli.hash` 使用。
//!
//! 参数解析、帮助与确认文案在对象层；这里只管状态读写与提示输出。

use std::fs;
use std::io;
use std::path::Path;

use crate::builtin::file::prompt;
use crate::builtin::file::prompt::Confirmation;
use crate::i18n::{tr, trf};
use crate::integrity::{self, report};
use crate::model::{Config, PathLayout};
use crate::utils::json;
use crate::utils::path::display_path;

/// 提示里的重建命令，与 `cli.hash.lock rebuild` 一致。
const REBUILD_COMMAND: &str = "byk cli.hash.lock rebuild";
/// 非终端确认提示的跳过方式，对应 `cli.hash.*` 的 `yes` 参数。
const SKIP_HINT: (&str, &str) = ("pass true for yes", "yes 传 true");

/// 开启哈希锁；`new` 为真时按当前文件重建。
pub(crate) fn lock(new: bool, yes: bool, layout: &PathLayout) -> Result<(), String> {
    if new {
        rebuild_and_enable(layout, yes)
    } else {
        enable(layout, yes)
    }
}

/// 关闭哈希锁；`remove` 为真时同时删除锁文件。
pub(crate) fn unlock(remove: bool, yes: bool, layout: &PathLayout) -> Result<(), String> {
    disable(layout, yes, remove)
}

/// 校验并返回报告文本与退出码。
pub(crate) fn verify(layout: &PathLayout) -> (String, i32) {
    report::verify_report(&integrity::check_full(layout))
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

/// 开锁：没有锁文件就按当前文件生成，有就沿用；已是开锁状态则不重新签名。
///
/// 沿用的旧锁文件必须先过合法性检查；已与当前文件冲突时，只有 `yes` 才照样锁上。
fn enable(layout: &PathLayout, yes: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;
    if config.lock_enabled() {
        eprintln!("{}", tr!("Lock is already enabled.", "哈希锁已经开启。"));
        return Ok(());
    }

    let lock_path = layout.lock_path();
    let mut conflicted = false;
    let bytes = match integrity::inspect_lock_file(layout).map_err(|reason| {
        trf!(
            "Invalid lock file: {}\nHint: run `{}` to rebuild it.",
            "锁文件无效：{}\n提示：运行 `{}` 重建它。",
            reason,
            REBUILD_COMMAND
        )
    })? {
        Some(verified) => {
            if !verified.consistent {
                if !yes {
                    return Err(tr!(
                        "The existing lock file already conflicts with the current alias files.\nHint: run `byk cli.hash.lock rebuild` to regenerate it, or pass true for yes to enable it anyway.",
                        "现有锁文件已与当前别名文件冲突。\n提示：运行 `byk cli.hash.lock rebuild` 重新生成，或 yes 传 true 仍要开启。"
                    )
                    .to_string());
                }
                conflicted = true;
            }
            fs::read(&lock_path).map_err(|e| {
                trf!(
                    "Failed to read {}: {}",
                    "读取 {} 失败：{}",
                    lock_path.display(),
                    e
                )
            })?
        }
        None => {
            let (_, bytes) = integrity::snapshot_bytes(layout, &config, integrity::now_unix())?;
            let text = String::from_utf8(bytes.clone())
                .map_err(|e| trf!("Failed to render lock file: {}", "生成锁文件失败：{}", e))?;
            json::write_text_atomic(&lock_path, &text)?;
            bytes
        }
    };

    config.set_lock_hash(&integrity::sha256_hex(&bytes));
    json::write_object(config.path(), config.object())?;
    eprintln!(
        "{}",
        trf!(
            "Lock enabled: {}",
            "已开启哈希锁：{}",
            display_path(&lock_path)
        )
    );
    if conflicted {
        eprintln!(
            "{}",
            tr!(
                "Warning: the current alias files conflict with the adopted lock file; run `byk cli.hash.lock rebuild` to accept them.",
                "警告：当前别名文件与沿用的锁文件冲突；运行 `byk cli.hash.lock rebuild` 接受当前文件。"
            )
        );
    }
    Ok(())
}

/// `lock rebuild`：按当前文件重建锁文件并开锁；旧锁文件（哪怕已损坏）会被覆盖。
fn rebuild_and_enable(layout: &PathLayout, yes: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;

    let lock_path = layout.lock_path();
    // 没有旧文件就没有可覆盖的东西，不必打断用户。
    let existing = fs::symlink_metadata(&lock_path).is_ok();
    if existing && !yes {
        let note = tr!(
            "(existing lock contents are discarded; later changes block alias execution)",
            "（现有锁文件内容会被丢弃；之后的变更会拦截别名执行）"
        );
        if !confirm_action(
            &lock_path,
            "rebuild",
            "new",
            tr!(
                "Rebuild the lock file from the current files and enable the lock?",
                "从当前文件重建锁文件并开启哈希锁？"
            ),
            note,
        )? {
            return Ok(());
        }
    }

    let (_, bytes) = integrity::snapshot_bytes(layout, &config, integrity::now_unix())?;
    let text = String::from_utf8(bytes.clone())
        .map_err(|e| trf!("Failed to render lock file: {}", "生成锁文件失败：{}", e))?;
    json::write_text_atomic(&lock_path, &text)?;

    config.set_lock_hash(&integrity::sha256_hex(&bytes));
    json::write_object(config.path(), config.object())?;
    eprintln!(
        "{}",
        trf!(
            "Lock rebuilt: {}",
            "已重建哈希锁：{}",
            display_path(&lock_path)
        )
    );
    Ok(())
}

/// 关锁；`remove` 同时删掉锁文件。已关锁时 `remove` 仍可用来单独删文件。
fn disable(layout: &PathLayout, yes: bool, remove: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;

    let lock_path = layout.lock_path();
    if config.lock_enabled() {
        if !yes {
            let (token, title, note) = if remove {
                (
                    "remove",
                    tr!(
                        "Disable the lock and remove the lock file?",
                        "关闭哈希锁并删除锁文件？"
                    ),
                    tr!(
                        "(alias execution will no longer be verified; the lock file will be deleted)",
                        "（别名执行将不再校验；锁文件会被删除）"
                    ),
                )
            } else {
                (
                    "unlock",
                    tr!("Disable the lock?", "关闭哈希锁？"),
                    tr!(
                        "(alias execution will no longer be verified; disable only after confirming the current changes are legitimate)",
                        "（别名执行将不再校验；仅在确认当前变更是合法的之后再关闭）"
                    ),
                )
            };
            let tty_verb = if remove { "remove" } else { "unlock" };
            if !confirm_action(&lock_path, tty_verb, token, title, note)? {
                return Ok(());
            }
        }

        config.clear_lock();
        json::write_object(config.path(), config.object())?;
        eprintln!("{}", tr!("Lock disabled.", "已关闭哈希锁。"));
    } else if !remove {
        eprintln!("{}", tr!("Lock is already disabled.", "哈希锁已经关闭。"));
        return Ok(());
    } else if !yes
        && !confirm_action(
            &lock_path,
            "remove",
            "remove",
            tr!("Remove the lock file?", "删除锁文件？"),
            tr!("(the lock is already disabled)", "（哈希锁已经关闭）"),
        )?
    {
        return Ok(());
    }

    if remove {
        remove_lock_file(&lock_path)?;
    }
    Ok(())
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

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("alias")).unwrap();
        let layout = PathLayout::from_dirs(root.to_path_buf(), root.join("alias"));
        (temp, layout)
    }

    fn reload(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    #[test]
    fn lock_and_unlock_keep_the_file() {
        let (_temp, layout) = fixture();

        lock(false, false, &layout).unwrap();
        assert!(layout.lock_path().exists());
        assert!(Config::load(&layout.config_path()).lock_enabled());

        unlock(false, true, &layout).unwrap();
        let config = Config::load(&layout.config_path());
        assert!(!config.lock_enabled());
        assert!(layout.lock_path().exists());
    }

    #[test]
    fn lock_is_silent_but_unlock_requires_confirmation() {
        let (_temp, layout) = fixture();

        // `lock` 无交互；`yes` 在没有确认步骤时被忽略。
        lock(false, true, &layout).unwrap();
        assert!(Config::load(&layout.config_path()).lock_enabled());

        let error =
            prompt::test_support::with_non_tty(|| unlock(false, false, &layout)).unwrap_err();
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
        assert!(Config::load(&layout.config_path()).lock_enabled());
    }

    #[test]
    fn unlock_remove_deletes_the_file_even_when_already_off() {
        let (temp, layout) = fixture();
        lock(false, false, &layout).unwrap();
        unlock(false, true, &layout).unwrap();

        let layout = reload(&temp);
        unlock(true, true, &layout).unwrap();
        assert!(!layout.lock_path().exists());
    }

    #[test]
    fn verify_off_and_on() {
        let (temp, layout) = fixture();
        let (text, code) = verify(&layout);
        assert_eq!(code, 0);
        assert_eq!(text, "Hash: unlocked\n");

        lock(false, false, &layout).unwrap();
        let layout = reload(&temp);
        let (text, code) = verify(&layout);
        assert_eq!(code, 0);
        assert!(text.contains("Hash: "));
        assert!(text.contains("Domains:"));
    }

    #[test]
    fn lock_new_rebuilds_invalid_lock_file() {
        let (temp, layout) = fixture();
        lock(false, false, &layout).unwrap();
        fs::write(layout.lock_path(), "{bad").unwrap();
        lock(true, true, &layout).unwrap();

        let layout = reload(&temp);
        let (_, code) = verify(&layout);
        assert_eq!(code, 0);
    }

    #[test]
    fn lock_refuses_invalid_lock_file_without_new() {
        let (_temp, layout) = fixture();
        fs::create_dir_all(layout.lock_path().parent().unwrap()).unwrap();
        fs::write(layout.lock_path(), "{not json").unwrap();

        let error = lock(false, false, &layout).unwrap_err();
        assert!(error.contains("Invalid lock file"), "{error}");
        assert!(!Config::load(&layout.config_path()).lock_enabled());
    }

    #[test]
    fn lock_refuses_a_conflicting_lock_file_without_yes() {
        let (temp, layout) = fixture();
        lock(false, false, &layout).unwrap();
        unlock(false, true, &layout).unwrap();
        fs::write(
            layout.alias_dir().join("new.byk.json"),
            r#"{"new":"echo hi"}"#,
        )
        .unwrap();

        let error = lock(false, false, &layout).unwrap_err();
        assert!(error.contains("already conflicts"), "{error}");
        assert!(!Config::load(&layout.config_path()).lock_enabled());

        lock(false, true, &layout).unwrap();
        let layout = reload(&temp);
        assert!(Config::load(&layout.config_path()).lock_enabled());
        let (_, code) = verify(&layout);
        assert_eq!(code, 1);
    }

    #[test]
    fn lock_new_confirms_only_when_a_lock_file_exists() {
        let (_temp, layout) = fixture();

        // 没有旧文件：直接生成，无需确认。
        lock(true, false, &layout).unwrap();
        assert!(layout.lock_path().exists());

        // 已有旧文件：非 TTY 没有 yes 时拒绝。
        let error = prompt::test_support::with_non_tty(|| lock(true, false, &layout)).unwrap_err();
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
    }
}
