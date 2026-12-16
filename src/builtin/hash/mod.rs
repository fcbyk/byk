//! `byk -c hash`：别名文件完整性哈希锁的开锁、关锁、重建与校验。

use std::fs;
use std::io;
use std::path::Path;

use colored::Colorize;

use crate::builtin::file::prompt;
use crate::builtin::file::prompt::Confirmation;
use crate::integrity::{self, report};
use crate::model::{Config, PathLayout};
use crate::output::table;
use crate::utils::io::write_stdout;
use crate::utils::json;
use crate::utils::path::display_path;

const USAGE: &str = "byk -c hash [COMMAND [OPTIONS]]";

const VERBS: &[(&str, &str)] = &[
    ("lock", "Enable the lock, reusing the existing lock file"),
    ("unlock", "Disable the lock"),
    ("verify", "Verify files and print lock details"),
];

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--yes" | "-y" => Some("Skip confirmation"),
        "--new" => Some("Rebuild the lock file from current files"),
        "--remove" | "--rm" => Some("Remove the lock file"),
        _ => VERBS
            .iter()
            .find(|(name, _)| *name == candidate)
            .map(|(_, description)| *description),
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
            let (text, code) = report::verify_report(&integrity::check_full(layout));
            write_stdout(text.as_bytes())?;
            Ok(code)
        }
        other => Err(format!(
            "Unknown hash command: {other:?}\nHint: run `byk -c hash -h`"
        )),
    }
}

fn expect_no_args(args: &[String], verb: &str) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("hash {verb} takes no arguments"))
    }
}

/// 交互确认：只有终端里接受确认词才继续；非终端须显式带 --yes。
fn confirm_action(
    path: &Path,
    tty_verb: &str,
    token: &str,
    title: &str,
    note: &str,
) -> Result<bool, String> {
    prompt::require_tty(path, tty_verb)?;
    match prompt::confirm_word(path, token, title, Some(note))? {
        Confirmation::Confirmed => Ok(true),
        Confirmation::Cancelled => {
            eprintln!("Cancelled.");
            Ok(false)
        }
        Confirmation::Mismatch => {
            eprintln!("Confirmation does not match. Cancelled.");
            Ok(false)
        }
    }
}

fn help(layout: &PathLayout) -> String {
    let commands: Vec<(String, &str)> = VERBS
        .iter()
        .map(|(name, description)| ((*name).to_string(), *description))
        .collect();
    let options = vec![
        (
            "--new".to_string(),
            "Rebuild the lock from current files (with `lock`)",
        ),
        (
            "--remove, --rm".to_string(),
            "Remove the lock file (with `unlock`)",
        ),
        (
            "--yes, -y".to_string(),
            "Skip confirmation (with `lock --new` / `unlock`)",
        ),
        (
            "--help, -h".to_string(),
            "Show this help (alone or after a command)",
        ),
    ];

    let mut output = String::from("\n");
    output.push_str(&format!("{}\n\n", report::hash_line(layout)));
    output.push_str("Verify alias files against the integrity lock.\n\n");
    output.push_str(&format!("{} {}\n\n", "Usage:".green().bold(), USAGE));
    output.push_str(&table::section("Commands:", &commands));
    output.push('\n');
    output.push_str(&table::section("Options (after the command):", &options));
    output.push('\n');
    output.push_str(&format!(
        "{}\n",
        "Bare `byk -c hash` shows this page.".dimmed()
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
                return Err(format!(
                    "Unknown option for hash lock: {other}\nHint: `lock` takes --new, --yes or -y"
                ));
            }
        }
    }

    if new {
        rebuild_and_enable(layout, yes)?;
    } else {
        enable(layout, yes)?;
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
                return Err(format!(
                    "Unknown option for hash unlock: {other}\nHint: `unlock` takes --remove, --rm, --yes or -y"
                ));
            }
        }
    }

    disable(layout, yes, remove)?;
    Ok(0)
}

/// 开锁：没有锁文件就按当前文件生成，有就沿用；已是开锁状态则不重新签名。
///
/// 沿用的旧锁文件必须先过合法性检查；已与当前文件冲突时，只有 `-y` 才照样锁上。
fn enable(layout: &PathLayout, yes: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;
    if config.lock_enabled() {
        eprintln!("Lock is already enabled.");
        return Ok(());
    }

    let lock_path = layout.lock_path();
    let mut conflicted = false;
    let bytes = match integrity::inspect_lock_file(layout).map_err(|reason| {
        format!("Invalid lock file: {reason}\nHint: run `byk -c hash lock --new` to rebuild it.")
    })? {
        Some(verified) => {
            if !verified.consistent {
                if !yes {
                    return Err(
                        "The existing lock file already conflicts with the current alias files.\nHint: run `byk -c hash lock --new` to regenerate it, or add `--yes` to enable it anyway."
                            .to_string(),
                    );
                }
                conflicted = true;
            }
            fs::read(&lock_path)
                .map_err(|e| format!("Failed to read {}: {e}", lock_path.display()))?
        }
        None => {
            let (_, bytes) = integrity::snapshot_bytes(layout, &config, integrity::now_unix())?;
            let text = String::from_utf8(bytes.clone())
                .map_err(|e| format!("Failed to render lock file: {e}"))?;
            json::write_text_atomic(&lock_path, &text)?;
            bytes
        }
    };

    config.set_lock_hash(&integrity::sha256_hex(&bytes));
    json::write_object(config.path(), config.object())?;
    eprintln!("Lock enabled: {}", display_path(&lock_path));
    if conflicted {
        eprintln!(
            "Warning: the current alias files conflict with the adopted lock file; run `byk -c hash lock --new` to accept them."
        );
    }
    Ok(())
}

/// `lock --new`：按当前文件重建锁文件并开锁；旧锁文件（哪怕已损坏）会被覆盖。
fn rebuild_and_enable(layout: &PathLayout, yes: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;

    let lock_path = layout.lock_path();
    // 没有旧文件就没有可覆盖的东西，不必打断用户。
    let existing = fs::symlink_metadata(&lock_path).is_ok();
    if existing && !yes {
        let note = "(existing lock contents are discarded; later changes block alias execution)";
        if !confirm_action(
            &lock_path,
            "rebuild",
            "new",
            "Rebuild the lock file from the current files and enable the lock?",
            note,
        )? {
            return Ok(());
        }
    }

    let (_, bytes) = integrity::snapshot_bytes(layout, &config, integrity::now_unix())?;
    let text =
        String::from_utf8(bytes.clone()).map_err(|e| format!("Failed to render lock file: {e}"))?;
    json::write_text_atomic(&lock_path, &text)?;

    config.set_lock_hash(&integrity::sha256_hex(&bytes));
    json::write_object(config.path(), config.object())?;
    eprintln!("Lock rebuilt: {}", display_path(&lock_path));
    Ok(())
}

/// 关锁；`remove` 同时删掉锁文件。已关锁时 `--remove` 仍可用来单独删文件。
fn disable(layout: &PathLayout, yes: bool, remove: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;

    let lock_path = layout.lock_path();
    if config.lock_enabled() {
        if !yes {
            let (token, title, note) = if remove {
                (
                    "remove",
                    "Disable the lock and remove the lock file?",
                    "(alias execution will no longer be verified; the lock file will be deleted)",
                )
            } else {
                (
                    "unlock",
                    "Disable the lock?",
                    "(alias execution will no longer be verified; disable only after confirming the current changes are legitimate)",
                )
            };
            let tty_verb = if remove { "remove" } else { "unlock" };
            if !confirm_action(&lock_path, tty_verb, token, title, note)? {
                return Ok(());
            }
        }

        config.clear_lock();
        json::write_object(config.path(), config.object())?;
        eprintln!("Lock disabled.");
    } else if !remove {
        eprintln!("Lock is already disabled.");
        return Ok(());
    } else if !yes
        && !confirm_action(
            &lock_path,
            "remove",
            "remove",
            "Remove the lock file?",
            "(the lock is already disabled)",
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
            eprintln!("Removed {}", display_path(path));
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!("No lock file to remove: {}", display_path(path));
            Ok(())
        }
        Err(error) => Err(format!("Failed to remove {}: {error}", path.display())),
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

        let error = run(&words(&["unlock"]), &layout).unwrap_err();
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
        let error = run(&words(&["lock", "--new"]), &layout).unwrap_err();
        assert!(
            error.contains("without confirmation; pass --yes"),
            "{error}"
        );
    }
}
