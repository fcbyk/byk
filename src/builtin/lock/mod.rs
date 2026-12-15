//! `byk -c lock`：别名文件完整性锁的开关、刷新、删除与校验。

use std::fs;
use std::io;

use colored::Colorize;

use crate::builtin::file::prompt;
use crate::builtin::file::prompt::Confirmation;
use crate::integrity::{self, report};
use crate::model::{Config, PathLayout};
use crate::output::table;
use crate::utils::io::write_stdout;
use crate::utils::json;
use crate::utils::path::display_path;

const USAGE: &str = "byk -c lock [OPTIONS] [COMMAND]";

const VERBS: &[(&str, &str)] = &[
    ("on", "Enable the lock"),
    ("off", "Disable the lock"),
    ("switch", "Toggle the lock (default)"),
    ("refresh", "Rebuild the lock file from current files"),
    ("delete", "Remove the lock file (only when off)"),
    ("verify", "Verify files and print lock details"),
];

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--yes" | "-y" => Some("Skip confirmation"),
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
    let flags: &[&str] = if matches!(verb, "on" | "off" | "switch" | "refresh") {
        &["--yes", "-y", "--help", "-h"]
    } else {
        &["--help", "-h"]
    };
    flags
        .iter()
        .filter(|flag| flag.starts_with(partial))
        .map(|flag| (*flag).to_string())
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let Some((verb, rest)) = args.split_first() else {
        return toggle(layout, false);
    };

    match verb.as_str() {
        "-h" | "--help" => {
            if !rest.is_empty() {
                return Err("help takes no arguments".to_string());
            }
            write_stdout(help().as_bytes())?;
            Ok(0)
        }
        "on" => {
            let yes = parse_yes(rest, "on")?;
            enable(layout, yes)?;
            Ok(0)
        }
        "off" => {
            let yes = parse_yes(rest, "off")?;
            disable(layout, yes)?;
            Ok(0)
        }
        "switch" => {
            let yes = parse_yes(rest, "switch")?;
            toggle(layout, yes)
        }
        "refresh" => refresh(rest, layout),
        "delete" => {
            expect_no_args(rest, "delete")?;
            delete(layout)?;
            Ok(0)
        }
        "verify" => {
            expect_no_args(rest, "verify")?;
            let (text, code) = report::verify_report(&integrity::check_full(layout));
            write_stdout(text.as_bytes())?;
            Ok(code)
        }
        other => Err(format!(
            "Unknown lock command: {other:?}\nHint: run `byk -c lock -h`"
        )),
    }
}

fn parse_yes(args: &[String], verb: &str) -> Result<bool, String> {
    let mut yes = false;
    for arg in args {
        match arg.as_str() {
            "--yes" | "-y" => yes = true,
            other => {
                return Err(format!(
                    "Unknown option for lock {verb}: {other}\nHint: `lock {verb}` takes only --yes or -y"
                ));
            }
        }
    }
    Ok(yes)
}

/// 交互确认：只有终端里接受确认词才继续；非终端须显式带 --yes。
fn confirm_action(
    path: &std::path::Path,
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

fn expect_no_args(args: &[String], verb: &str) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("lock {verb} takes no arguments"))
    }
}

fn help() -> String {
    let commands: Vec<(String, &str)> = VERBS
        .iter()
        .map(|(name, description)| ((*name).to_string(), *description))
        .collect();
    let options = vec![
        ("--help, -h".to_string(), "Show this help"),
        (
            "--yes, -y".to_string(),
            "Skip confirmation (on/off/switch/refresh)",
        ),
    ];

    let mut output = String::from("\n");
    output.push_str("Verify alias files against the integrity lock.\n\n");
    output.push_str(&format!("{} {}\n\n", "Usage:".green().bold(), USAGE));
    output.push_str(&table::section("Options:", &options));
    output.push('\n');
    output.push_str(&table::section("Commands:", &commands));
    output.push('\n');
    output.push_str(&format!(
        "{}\n",
        "Running `byk -c lock` without a command toggles the lock.".dimmed()
    ));
    output.push('\n');
    output
}

fn toggle(layout: &PathLayout, yes: bool) -> Result<i32, String> {
    let config = Config::load(&layout.config_path());
    if config.lock_enabled() {
        disable(layout, yes)?;
    } else {
        enable(layout, yes)?;
    }
    Ok(0)
}

fn enable(layout: &PathLayout, yes: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;
    if config.lock_enabled() {
        eprintln!("Lock is already enabled.");
        return Ok(());
    }

    let lock_path = layout.lock_path();
    if !yes
        && !confirm_action(
            &lock_path,
            "enable",
            "on",
            "Enable the integrity lock?",
            "(current alias files and domain config will be fingerprinted; later changes block alias execution)",
        )?
    {
        return Ok(());
    }

    let bytes = if lock_path.exists() {
        fs::read(&lock_path).map_err(|e| format!("Failed to read {}: {e}", lock_path.display()))?
    } else {
        let (_, bytes) = integrity::snapshot_bytes(layout, &config, integrity::now_unix())?;
        let text = String::from_utf8(bytes.clone())
            .map_err(|e| format!("Failed to render lock file: {e}"))?;
        json::write_text_atomic(&lock_path, &text)?;
        bytes
    };

    config.set_lock_hash(&integrity::sha256_hex(&bytes));
    json::write_object(config.path(), config.object())?;
    eprintln!("Lock enabled: {}", display_path(&lock_path));
    Ok(())
}

fn disable(layout: &PathLayout, yes: bool) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    config.check_writable()?;
    if !config.lock_enabled() {
        eprintln!("Lock is already disabled.");
        return Ok(());
    }

    if !yes
        && !confirm_action(
            &layout.config_path(),
            "disable",
            "off",
            "Disable the integrity lock?",
            "(alias execution will no longer be verified; disable only after confirming the current changes are legitimate)",
        )?
    {
        return Ok(());
    }

    config.clear_lock();
    json::write_object(config.path(), config.object())?;
    eprintln!("Lock disabled.");
    Ok(())
}

fn refresh(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let yes = parse_yes(args, "refresh")?;

    let lock_path = layout.lock_path();
    match fs::symlink_metadata(&lock_path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(format!(
                "Lock file not found: {}\nHint: run `byk -c lock on` to create it.",
                display_path(&lock_path)
            ));
        }
        Err(error) => {
            return Err(format!(
                "Failed to inspect {}: {error}",
                lock_path.display()
            ));
        }
    }

    if !yes
        && !confirm_action(
            &lock_path,
            "rebuild",
            "refresh",
            "This will rebuild the lock file from the current files:",
            "(existing lock contents are discarded)",
        )?
    {
        return Ok(0);
    }

    let mut config = Config::load(&layout.config_path());
    let was_enabled = config.lock_enabled();
    if was_enabled {
        config.check_writable()?;
    }

    let (_, bytes) = integrity::snapshot_bytes(layout, &config, integrity::now_unix())?;
    let text =
        String::from_utf8(bytes.clone()).map_err(|e| format!("Failed to render lock file: {e}"))?;
    json::write_text_atomic(&lock_path, &text)?;

    if was_enabled {
        config.set_lock_hash(&integrity::sha256_hex(&bytes));
        json::write_object(config.path(), config.object())?;
    }
    eprintln!("Lock file refreshed: {}", display_path(&lock_path));
    Ok(0)
}

fn delete(layout: &PathLayout) -> Result<(), String> {
    let config = Config::load(&layout.config_path());
    config.check_writable()?;
    if config.lock_enabled() {
        return Err(
            "Cannot delete the lock file while the lock is enabled\nHint: run `byk -c lock off` first."
                .to_string(),
        );
    }

    let lock_path = layout.lock_path();
    match fs::remove_file(&lock_path) {
        Ok(()) => {
            eprintln!("Removed {}", display_path(&lock_path));
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(format!("No lock file: {}", display_path(&lock_path)))
        }
        Err(error) => Err(format!("Failed to remove {}: {error}", lock_path.display())),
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
    fn completes_verbs_and_refresh_flags() {
        assert_eq!(
            complete(&words(&[]), ""),
            vec!["on", "off", "switch", "refresh", "delete", "verify"]
        );
        assert_eq!(
            complete(&words(&["refresh"]), "-"),
            vec!["--yes", "-y", "--help", "-h"]
        );
        assert_eq!(
            complete(&words(&["on"]), "-"),
            vec!["--yes", "-y", "--help", "-h"]
        );
    }

    #[test]
    fn switches_and_reports_state() {
        let (_temp, layout) = fixture();

        assert_eq!(run(&words(&["switch", "--yes"]), &layout).unwrap(), 0);
        assert!(layout.lock_path().exists());
        let config = Config::load(&layout.config_path());
        assert!(config.lock_enabled());

        assert_eq!(run(&words(&["on", "--yes"]), &layout).unwrap(), 0);
        assert_eq!(run(&words(&["switch", "--yes"]), &layout).unwrap(), 0);
        let config = Config::load(&layout.config_path());
        assert!(!config.lock_enabled());
        assert!(layout.lock_path().exists());
    }

    #[test]
    fn state_changes_require_confirmation_outside_tty() {
        let (_temp, layout) = fixture();

        let error = run(&words(&["on"]), &layout).unwrap_err();
        assert!(
            error.contains("without confirmation; pass --yes"),
            "{error}"
        );
        assert!(!Config::load(&layout.config_path()).lock_enabled());

        run(&words(&["on", "--yes"]), &layout).unwrap();
        let error = run(&words(&["off"]), &layout).unwrap_err();
        assert!(
            error.contains("without confirmation; pass --yes"),
            "{error}"
        );
        assert!(Config::load(&layout.config_path()).lock_enabled());

        let error = run(&words(&["switch"]), &layout).unwrap_err();
        assert!(
            error.contains("without confirmation; pass --yes"),
            "{error}"
        );

        run(&words(&["off", "-y"]), &layout).unwrap();
        assert!(!Config::load(&layout.config_path()).lock_enabled());
    }

    #[test]
    fn delete_requires_off_state() {
        let (_temp, layout) = fixture();
        run(&words(&["on", "--yes"]), &layout).unwrap();

        let error = run(&words(&["delete"]), &layout).unwrap_err();
        assert!(error.contains("lock off"), "{error}");

        run(&words(&["off", "--yes"]), &layout).unwrap();
        run(&words(&["delete"]), &layout).unwrap();
        assert!(!layout.lock_path().exists());
        assert!(
            run(&words(&["delete"]), &layout)
                .unwrap_err()
                .contains("No lock file")
        );
    }

    #[test]
    fn verify_off_and_on() {
        let (temp, layout) = fixture();
        let (text, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 0);
        assert_eq!(text, "Lock: undo\n");

        run(&words(&["on", "--yes"]), &layout).unwrap();
        let layout = reload(&temp);
        let (text, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 0);
        assert!(text.contains("Lock: "));
        assert!(text.contains("Domains:"));
    }

    #[test]
    fn refresh_rebuilds_invalid_lock_file_when_enabled() {
        let (temp, layout) = fixture();
        run(&words(&["on", "--yes"]), &layout).unwrap();
        fs::write(layout.lock_path(), "{bad").unwrap();
        run(&words(&["refresh", "--yes"]), &layout).unwrap();

        let layout = reload(&temp);
        let (_, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 0);
    }

    #[test]
    fn refresh_requires_existing_lock_file() {
        let (_temp, layout) = fixture();
        let error = run(&words(&["refresh", "--yes"]), &layout).unwrap_err();
        assert!(error.contains("Lock file not found"), "{error}");
    }

    #[test]
    fn refresh_preserves_off_state() {
        let (_temp, layout) = fixture();
        run(&words(&["on", "--yes"]), &layout).unwrap();
        run(&words(&["off", "--yes"]), &layout).unwrap();

        run(&words(&["refresh", "--yes"]), &layout).unwrap();
        assert!(!Config::load(&layout.config_path()).lock_enabled());
        assert!(layout.lock_path().exists());
    }

    #[test]
    fn on_with_existing_invalid_lock_file_records_its_hash() {
        let (temp, layout) = fixture();
        fs::create_dir_all(layout.lock_path().parent().unwrap()).unwrap();
        fs::write(layout.lock_path(), "{not json").unwrap();
        run(&words(&["on", "--yes"]), &layout).unwrap();

        let layout = reload(&temp);
        let config = Config::load(&layout.config_path());
        assert!(config.lock_enabled());
        let (_, code) = report::verify_report(&integrity::check_full(&layout));
        assert_eq!(code, 1);
    }
}
