//! `cli.hash` 对象的函数：参数校验后转发到共享核心。

use super::params::{Param, Parsed};
use super::{HASH, help, parse_bool};
use crate::i18n::trf;
use crate::integrity::lock as imp;
use crate::integrity::report;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const UPDATE_PARAMS: &[Param] = &[Param::with_default("yes", "boolean", "false")];
pub(super) const REMOVE_PARAMS: &[Param] = &[Param::with_default("yes", "boolean", "false")];

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    let note = trf!(
        "All hash operations target the alias domain (the global alias directory); the work domain is not locked",
        "所有哈希操作都作用于 alias 域（全局别名目录），不锁 work 域"
    );
    write_stdout(help::render_with_note(&HASH, &note).as_bytes())?;
    Ok(Outcome::Done)
}

/// 只打印当前锁状态一行；判断有没有问题用 `hash.verify`。
pub(super) fn status(_parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    write_stdout(format!("{}\n", report::hash_line(layout)).as_bytes())?;
    Ok(Outcome::Done)
}

/// 在全局别名目录创建锁文件；没有别名文件或已有锁时报错。
pub(super) fn lock(_parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    imp::lock(&layout.alias_dir())?;
    Ok(Outcome::Done)
}

/// `yes`：按当前别名文件整体重建锁文件；没有锁文件时拒绝。
pub(super) fn update(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let yes = parse_yes("update", parsed.value("yes"))?;
    imp::update(yes, &layout.alias_dir())?;
    Ok(Outcome::Done)
}

/// `yes`：删除锁文件。
pub(super) fn remove(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let yes = parse_yes("remove", parsed.value("yes"))?;
    imp::remove(yes, &layout.alias_dir())?;
    Ok(Outcome::Done)
}

pub(super) fn verify(_parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let (text, code) = imp::verify(&layout.alias_dir());
    write_stdout(text.as_bytes())?;
    Ok(Outcome::from_code(code))
}

fn parse_yes(function: &str, token: &str) -> Result<bool, String> {
    match parse_bool(token) {
        Some(value) => Ok(value),
        None => Err(trf!(
            "hash.{} takes true, false, or a number for yes, got {:?}",
            "hash.{} 的 yes 只接受 true、false 或数字，得到 {:?}",
            function,
            token
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let alias = root.join("alias");
        fs::create_dir_all(&alias).unwrap();
        fs::write(alias.join("ops.byk.json"), r#"{"build":"echo hi"}"#).unwrap();
        let layout = PathLayout::from_dirs(root.to_path_buf(), alias);
        (temp, layout)
    }

    fn call_lock(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed = crate::object::params::parse("cli.hash.lock", &[], &args(values))?;
        lock(&parsed, layout)
    }

    fn call_update(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed = crate::object::params::parse("cli.hash.update", UPDATE_PARAMS, &args(values))?;
        update(&parsed, layout)
    }

    fn call_remove(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed = crate::object::params::parse("cli.hash.remove", REMOVE_PARAMS, &args(values))?;
        remove(&parsed, layout)
    }

    fn strip_ansi(text: &str) -> String {
        let mut output = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                output.push(c);
            }
        }
        output
    }

    #[test]
    fn zero_argument_functions_refuse_arguments() {
        for path in [
            "cli.hash.help",
            "cli.hash.status",
            "cli.hash.lock",
            "cli.hash.verify",
        ] {
            let error = crate::object::params::parse(path, &[], &args(&["extra"]))
                .err()
                .unwrap();
            assert_eq!(error, format!("{path} takes no arguments, got \"extra\""));
        }
    }

    #[test]
    fn update_and_remove_yes_default_to_false() {
        for (path, params) in [
            ("cli.hash.update", UPDATE_PARAMS),
            ("cli.hash.remove", REMOVE_PARAMS),
        ] {
            let parsed = crate::object::params::parse(path, params, &[]).unwrap();
            assert_eq!(parsed.value("yes"), "false");
            let parsed = crate::object::params::parse(path, params, &args(&["true"])).unwrap();
            assert_eq!(parsed.value("yes"), "true");
        }
    }

    #[test]
    fn yes_only_accepts_boolean_or_number_values() {
        let (_temp, layout) = fixture();
        assert_eq!(
            call_update(&["maybe"], &layout).err().unwrap(),
            "hash.update takes true, false, or a number for yes, got \"maybe\""
        );
        assert_eq!(
            call_remove(&["--yes"], &layout).err().unwrap(),
            "hash.remove takes true, false, or a number for yes, got \"--yes\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        assert_eq!(
            crate::object::params::parse(
                "cli.hash.update",
                UPDATE_PARAMS,
                &args(&["true", "more"])
            )
            .err()
            .unwrap(),
            "cli.hash.update takes at most 1 argument (yes), got extra \"more\""
        );
        assert_eq!(
            crate::object::params::parse(
                "cli.hash.remove",
                REMOVE_PARAMS,
                &args(&["true", "more"])
            )
            .err()
            .unwrap(),
            "cli.hash.remove takes at most 1 argument (yes), got extra \"more\""
        );
    }

    #[test]
    fn hash_help_lists_six_functions_without_dynamic_status() {
        let text = strip_ansi(&help::render_with_note(
            &HASH,
            &trf!(
                "All hash operations target the alias domain (the global alias directory); the work domain is not locked",
                "所有哈希操作都作用于 alias 域（全局别名目录），不锁 work 域"
            ),
        ));

        assert!(
            text.starts_with("# All hash operations target the alias domain"),
            "{text}"
        );
        assert!(text.contains("alias domain"), "{text}");
        assert!(text.contains("hash.help()"), "{text}");
        assert!(text.contains("hash.status()"), "{text}");
        assert!(text.contains("hash.lock()"), "{text}");
        assert!(text.contains("hash.update(yes: boolean = false)"), "{text}");
        assert!(text.contains("hash.remove(yes: boolean = false)"), "{text}");
        assert!(text.contains("hash.verify()"), "{text}");
        assert!(!text.contains("hash.unlock"), "{text}");
        assert!(!text.contains("Hash: unlocked"), "{text}");
        assert!(!text.contains("哈希:"), "{text}");
    }

    #[test]
    fn status_prints_the_current_lock_state_line() {
        let (_temp, layout) = fixture();
        let parsed = crate::object::params::parse("cli.hash.status", &[], &[]).unwrap();

        assert!(matches!(status(&parsed, &layout), Ok(Outcome::Done)));
        assert_eq!(strip_ansi(&report::hash_line(&layout)), "Hash: unlocked");
    }

    #[test]
    fn lock_update_remove_round_trip() {
        let (_temp, layout) = fixture();
        let lock_path = crate::integrity::lock_path(&layout.alias_dir());

        assert!(matches!(call_lock(&[], &layout), Ok(Outcome::Done)));
        assert!(lock_path.exists());
        assert!(strip_ansi(&report::hash_line(&layout)).starts_with("Hash: locked "));

        let parsed = crate::object::params::parse("cli.hash.verify", &[], &[]).unwrap();
        assert!(matches!(verify(&parsed, &layout), Ok(Outcome::Done)));

        assert!(matches!(call_update(&["true"], &layout), Ok(Outcome::Done)));
        assert!(matches!(call_remove(&["true"], &layout), Ok(Outcome::Done)));
        assert!(!lock_path.exists());
        assert_eq!(strip_ansi(&report::hash_line(&layout)), "Hash: unlocked");
    }

    #[test]
    fn non_tty_update_and_remove_hint_uses_object_arguments() {
        let (_temp, layout) = fixture();
        call_lock(&[], &layout).unwrap();

        let error =
            crate::prompt::test_support::with_non_tty(|| call_update(&[], &layout).err().unwrap());
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );

        let error =
            crate::prompt::test_support::with_non_tty(|| call_remove(&[], &layout).err().unwrap());
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
    }
}
