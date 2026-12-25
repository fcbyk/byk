//! `byk -c hash`：别名文件完整性哈希锁的开锁、关锁、重建与校验。

use std::fs;
use std::io;
use std::path::Path;

use colored::Colorize;

use crate::builtin::file::prompt;
use crate::builtin::file::prompt::Confirmation;
use crate::i18n::{Text, tr, trf};
use crate::integrity::{self, report};
use crate::model::{Config, PathLayout};
use crate::output::table;
use crate::utils::io::write_stdout;
use crate::utils::json;
use crate::utils::path::display_path;

const USAGE: Text = Text::new(
    "byk -c hash [COMMAND [OPTIONS]]",
    "byk -c hash [命令 [选项]]",
);

const VERBS: &[(&str, Text)] = &[
    (
        "lock",
        Text {
            en: "Enable the lock, reusing the existing lock file",
            zh: "开启哈希锁，复用现有锁文件",
        },
    ),
    (
        "unlock",
        Text {
            en: "Disable the lock",
            zh: "关闭哈希锁",
        },
    ),
    (
        "verify",
        Text {
            en: "Verify files and print lock details",
            zh: "校验文件并打印锁详情",
        },
    ),
];

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--yes" | "-y" => Some(tr!("Skip confirmation", "跳过确认")),
        "--new" => Some(tr!(
            "Rebuild the lock file from current files",
            "用当前文件重建锁文件"
        )),
        "--remove" | "--rm" => Some(tr!("Remove the lock file", "删除锁文件")),
        _ => VERBS
            .iter()
            .find(|(name, _)| *name == candidate)
            .map(|(_, description)| description.get()),
    }
}

pub(crate) fn complete(args: &[String], partial: &str) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        return if partial.starts_with('-') {
            ["--help", "-h"]
                .into_iter()
                .filter(|flag| flag.starts_with(partial))
                .map(str::to_string)
                .collect()
        } else {
            VERBS
                .iter()
                .map(|(name, _)| (*name).to_string())
                .filter(|name| name.starts_with(partial))
                .collect()
        };
    };

    if !partial.starts_with('-') {
        return Vec::new();
    }
    let flags: &[&str] = match verb {
        "lock" => &["--new", "--yes", "-y", "--help", "-h"],
        "unlock" => &["--remove", "--rm", "--yes", "-y", "--help", "-h"],
        _ => &["--help", "-h"],
    };
    flags
        .iter()
        .filter(|flag| flag.starts_with(partial))
        .map(|flag| (*flag).to_string())
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let Some((verb, rest)) = args.split_first() else {
        write_stdout(help(layout).as_bytes())?;
        return Ok(0);
    };

    if matches!(verb.as_str(), "-h" | "--help") {
        expect_no_args(rest, "help")?;
        write_stdout(help(layout).as_bytes())?;
        return Ok(0);
    }

    // 每个子命令都认 `-h`，但页面只有这一份：不认识的词照旧报错。
    let known = matches!(verb.as_str(), "lock" | "unlock" | "verify");
    if known
        && rest
            .iter()
            .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        write_stdout(help(layout).as_bytes())?;
        return Ok(0);
    }

    match verb.as_str() {
        "lock" => lock_command(rest, layout),
        "unlock" => unlock_command(rest, layout),
        "verify" => {
            expect_no_args(rest, "verify")?;
            let (text, code) = verify(layout);
            write_stdout(text.as_bytes())?;
            Ok(code)
        }
        other => Err(trf!(
            "Unknown hash command: {:?}\nHint: run `byk -c hash -h`",
            "未知 hash 命令：{:?}\n提示：运行 `byk -c hash -h`",
            other
        )),
    }
}

/// 提示文案按调用面切换：旧 `-c hash` 用 `--new` / `--yes` / `-c hash ...`，
/// 对象模式用函数参数与对象路径。
#[derive(Clone, Copy)]
pub(crate) enum Style {
    Builtin,
    Object,
}

impl Style {
    fn rebuild_command(self) -> &'static str {
        match self {
            Self::Builtin => "byk -c hash lock --new",
            Self::Object => "byk cli.hash.lock rebuild",
        }
    }

    fn skip_hint(self) -> (&'static str, &'static str) {
        match self {
            Self::Builtin => ("pass --yes", "请加 --yes"),
            Self::Object => ("pass true for yes", "yes 传 true"),
        }
    }
}

/// 共享实现：开启哈希锁；`new` 为真时按当前文件重建。
pub(crate) fn lock(
    new: bool,
    yes: bool,
    style: Style,
    layout: &PathLayout,
) -> Result<(), String> {
    if new {
        rebuild_and_enable(layout, yes, style)
    } else {
        enable(layout, yes, style)
    }
}

/// 共享实现：关闭哈希锁；`remove` 为真时同时删除锁文件。
pub(crate) fn unlock(
    remove: bool,
    yes: bool,
    style: Style,
    layout: &PathLayout,
) -> Result<(), String> {
    disable(layout, yes, remove, style)
}

/// 共享实现：校验并返回报告文本与退出码。
pub(crate) fn verify(layout: &PathLayout) -> (String, i32) {
    report::verify_report(&integrity::check_full(layout))
}

fn expect_no_args(args: &[String], verb: &str) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(trf!(
            "hash {} takes no arguments",
            "hash {} 不接受参数",
            verb
        ))
    }
}

/// 交互确认：只有终端里接受确认词才继续；非终端须显式跳过确认。
fn confirm_action(
    path: &Path,
    tty_verb: &str,
    token: &str,
    title: &str,
    note: &str,
    style: Style,
) -> Result<bool, String> {
    prompt::require_tty_with_hint(path, tty_verb, style.skip_hint())?;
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

fn help(layout: &PathLayout) -> String {
    let commands: Vec<(String, &str)> = VERBS
        .iter()
        .map(|(name, description)| ((*name).to_string(), description.get()))
        .collect();
    let options = vec![
        (
            "--new".to_string(),
            tr!(
                "Rebuild the lock from current files (with `lock`)",
                "用当前文件重建锁（配合 `lock`）"
            ),
        ),
        (
            "--remove, --rm".to_string(),
            tr!(
                "Remove the lock file (with `unlock`)",
                "删除锁文件（配合 `unlock`）"
            ),
        ),
        (
            "--yes, -y".to_string(),
            tr!(
                "Skip confirmation (with `lock --new` / `unlock`)",
                "跳过确认（配合 `lock --new` / `unlock`）"
            ),
        ),
        (
            "--help, -h".to_string(),
            tr!(
                "Show this help (alone or after a command)",
                "显示此帮助（单独使用或写在命令之后）"
            ),
        ),
    ];

    let mut output = String::from("\n");
    output.push_str(&format!("{}\n\n", report::hash_line(layout)));
    output.push_str(tr!(
        "Verify alias files against the integrity lock.\n\n",
        "按完整性哈希锁校验别名文件。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&table::section(tr!("Commands:", "命令:"), &commands));
    output.push('\n');
    output.push_str(&table::section(
        tr!("Options (after the command):", "选项（写在命令之后）:"),
        &options,
    ));
    output.push('\n');
    output.push_str(&format!(
        "{}\n",
        tr!(
            "Bare `byk -c hash` shows this page.",
            "直接运行 `byk -c hash` 即显示本页。"
        )
        .dimmed()
    ));
    output.push('\n');
    output
}

fn lock_command(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let mut new = false;
    let mut yes = false;
    for arg in args {
        match arg.as_str() {
            "--new" => new = true,
            "--yes" | "-y" => yes = true,
            other => {
                return Err(trf!(
                    "Unknown option for hash lock: {}\nHint: `lock` takes --new, --yes or -y",
                    "hash lock 的未知选项：{}\n提示：`lock` 接受 --new、--yes 或 -y",
                    other
                ));
            }
        }
    }

    if new {
        rebuild_and_enable(layout, yes, Style::Builtin)?;
    } else {
        enable(layout, yes, Style::Builtin)?;
    }
    Ok(0)
}

fn unlock_command(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let mut remove = false;
    let mut yes = false;
    for arg in args {
        match arg.as_str() {
            "--remove" | "--rm" => remove = true,
            "--yes" | "-y" => yes = true,
            other => {
                return Err(trf!(
                    "Unknown option for hash unlock: {}\nHint: `unlock` takes --remove, --rm, --yes or -y",
                    "hash unlock 的未知选项：{}\n提示：`unlock` 接受 --remove、--rm、--yes 或 -y",
                    other
                ));
            }
        }
    }

    disable(layout, yes, remove, Style::Builtin)?;
    Ok(0)
}

/// 开锁：没有锁文件就按当前文件生成，有就沿用；已是开锁状态则不重新签名。
///
/// 沿用的旧锁文件必须先过合法性检查；已与当前文件冲突时，只有 `-y` 才照样锁上。
fn enable(layout: &PathLayout, yes: bool, style: Style) -> Result<(), String> {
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
            style.rebuild_command()
        )
    })? {
        Some(verified) => {
            if !verified.consistent {
                if !yes {
                    return Err(match style {
                        Style::Builtin => tr!(
                            "The existing lock file already conflicts with the current alias files.\nHint: run `byk -c hash lock --new` to regenerate it, or add `--yes` to enable it anyway.",
                            "现有锁文件已与当前别名文件冲突。\n提示：运行 `byk -c hash lock --new` 重新生成，或加 `--yes` 仍要开启。"
                        )
                        .to_string(),
                        Style::Object => tr!(
                            "The existing lock file already conflicts with the current alias files.\nHint: run `byk cli.hash.lock rebuild` to regenerate it, or pass true for yes to enable it anyway.",
                            "现有锁文件已与当前别名文件冲突。\n提示：运行 `byk cli.hash.lock rebuild` 重新生成，或 yes 传 true 仍要开启。"
                        )
                        .to_string(),
                    });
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
            match style {
                Style::Builtin => tr!(
                    "Warning: the current alias files conflict with the adopted lock file; run `byk -c hash lock --new` to accept them.",
                    "警告：当前别名文件与沿用的锁文件冲突；运行 `byk -c hash lock --new` 接受当前文件。"
                ),
                Style::Object => tr!(
                    "Warning: the current alias files conflict with the adopted lock file; run `byk cli.hash.lock rebuild` to accept them.",
                    "警告：当前别名文件与沿用的锁文件冲突；运行 `byk cli.hash.lock rebuild` 接受当前文件。"
                ),
            }
        );
    }
    Ok(())
}

/// `lock --new`：按当前文件重建锁文件并开锁；旧锁文件（哪怕已损坏）会被覆盖。
fn rebuild_and_enable(layout: &PathLayout, yes: bool, style: Style) -> Result<(), String> {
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
            style,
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

/// 关锁；`remove` 同时删掉锁文件。已关锁时 `--remove` 仍可用来单独删文件。
fn disable(layout: &PathLayout, yes: bool, remove: bool, style: Style) -> Result<(), String> {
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
            if !confirm_action(&lock_path, tty_verb, token, title, note, style)? {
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
            style,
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
    use crate::model::PathLayout;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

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
    fn completes_verbs_and_flags() {
        assert_eq!(complete(&words(&[]), ""), vec!["lock", "unlock", "verify"]);
        assert_eq!(
            complete(&words(&["lock"]), "-"),
            vec!["--new", "--yes", "-y", "--help", "-h"]
        );
        assert_eq!(
            complete(&words(&["unlock"]), "--r"),
            vec!["--remove", "--rm"]
        );
    }

    #[test]
    fn lock_and_unlock_keep_the_file() {
        let (_temp, layout) = fixture();

        run(&words(&["lock"]), &layout).unwrap();
        assert!(layout.lock_path().exists());
        assert!(Config::load(&layout.config_path()).lock_enabled());

        run(&words(&["unlock", "--yes"]), &layout).unwrap();
        let config = Config::load(&layout.config_path());
        assert!(!config.lock_enabled());
        assert!(layout.lock_path().exists());
    }

    #[test]
    fn lock_is_silent_but_unlock_requires_confirmation() {
        let (_temp, layout) = fixture();

        // `lock` 无交互；`-y` 在没有确认步骤时被忽略。
        run(&words(&["lock", "-y"]), &layout).unwrap();
        assert!(Config::load(&layout.config_path()).lock_enabled());

        let error =
            prompt::test_support::with_non_tty(|| run(&words(&["unlock"]), &layout)).unwrap_err();
        assert!(
            error.contains("without confirmation; pass --yes"),
            "{error}"
        );
        assert!(Config::load(&layout.config_path()).lock_enabled());
    }

    #[test]
    fn unlock_remove_deletes_the_file_even_when_already_off() {
        let (temp, layout) = fixture();
        run(&words(&["lock"]), &layout).unwrap();
        run(&words(&["unlock", "--yes"]), &layout).unwrap();

        let layout = reload(&temp);
        run(&words(&["unlock", "--remove", "--yes"]), &layout).unwrap();
        assert!(!layout.lock_path().exists());
    }

    #[test]
    fn verify_off_and_on() {
        let (temp, layout) = fixture();
        let (text, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 0);
        assert_eq!(text, "Hash: unlocked\n");

        run(&words(&["lock"]), &layout).unwrap();
        let layout = reload(&temp);
        let (text, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 0);
        assert!(text.contains("Hash: "));
        assert!(text.contains("Domains:"));
    }

    #[test]
    fn lock_new_rebuilds_invalid_lock_file() {
        let (temp, layout) = fixture();
        run(&words(&["lock"]), &layout).unwrap();
        fs::write(layout.lock_path(), "{bad").unwrap();
        run(&words(&["lock", "--new", "--yes"]), &layout).unwrap();

        let layout = reload(&temp);
        let (_, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 0);
    }

    #[test]
    fn lock_refuses_invalid_lock_file_without_new() {
        let (_temp, layout) = fixture();
        fs::create_dir_all(layout.lock_path().parent().unwrap()).unwrap();
        fs::write(layout.lock_path(), "{not json").unwrap();

        let error = run(&words(&["lock"]), &layout).unwrap_err();
        assert!(error.contains("Invalid lock file"), "{error}");
        assert!(!Config::load(&layout.config_path()).lock_enabled());
    }

    #[test]
    fn lock_refuses_a_conflicting_lock_file_without_yes() {
        let (temp, layout) = fixture();
        run(&words(&["lock"]), &layout).unwrap();
        run(&words(&["unlock", "--yes"]), &layout).unwrap();
        fs::write(
            layout.alias_dir().join("new.byk.json"),
            r#"{"new":"echo hi"}"#,
        )
        .unwrap();

        let error = run(&words(&["lock"]), &layout).unwrap_err();
        assert!(error.contains("already conflicts"), "{error}");
        assert!(!Config::load(&layout.config_path()).lock_enabled());

        run(&words(&["lock", "--yes"]), &layout).unwrap();
        let layout = reload(&temp);
        assert!(Config::load(&layout.config_path()).lock_enabled());
        let (_, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 1);
    }

    #[test]
    fn lock_new_confirms_only_when_a_lock_file_exists() {
        let (_temp, layout) = fixture();

        // 没有旧文件：直接生成，无需确认。
        run(&words(&["lock", "--new"]), &layout).unwrap();
        assert!(layout.lock_path().exists());

        // 已有旧文件：非 TTY 没有 --yes 时拒绝。
        let error = prompt::test_support::with_non_tty(|| run(&words(&["lock", "--new"]), &layout))
            .unwrap_err();
        assert!(
            error.contains("without confirmation; pass --yes"),
            "{error}"
        );
    }
}
