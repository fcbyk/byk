//! `cli.hash` 对象的函数：参数校验后转发到内置 hash 实现，旧 `-c hash` 行为不变。

use super::params::{Param, Parsed};
use super::{HASH, help, parse_bool};
use crate::builtin::hash as imp;
use crate::i18n::trf;
use crate::integrity::report;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const LOCK_PARAMS: &[Param] = &[
    Param::with_default("mode", "reuse | rebuild", "reuse"),
    Param::with_default("yes", "boolean", "false"),
];
pub(super) const UNLOCK_PARAMS: &[Param] = &[
    Param::with_default("mode", "keep | remove", "keep"),
    Param::with_default("yes", "boolean", "false"),
];

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(help::render(&HASH).as_bytes())?;
    Ok(Outcome::Done)
}

/// 只打印当前锁状态一行；判断有没有问题用 `hash.verify`。
pub(super) fn status(_parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    write_stdout(format!("{}\n", report::hash_line(layout)).as_bytes())?;
    Ok(Outcome::Done)
}

/// `mode [yes]`：`reuse`（默认）沿用现有锁文件，`rebuild` 按当前文件重建。
pub(super) fn lock(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let rebuild = match parsed.value("mode") {
        "reuse" => false,
        "rebuild" => true,
        other => {
            return Err(trf!(
                "hash.lock takes reuse or rebuild for mode, got {:?}",
                "hash.lock 的 mode 只接受 reuse 或 rebuild，得到 {:?}",
                other
            ));
        }
    };
    let yes = parse_yes("lock", parsed.value("yes"))?;
    imp::lock(rebuild, yes, imp::Style::Object, layout)?;
    Ok(Outcome::Done)
}

/// `mode [yes]`：`keep`（默认）保留锁文件，`remove` 同时删除锁文件。
pub(super) fn unlock(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let remove = match parsed.value("mode") {
        "keep" => false,
        "remove" => true,
        other => {
            return Err(trf!(
                "hash.unlock takes keep or remove for mode, got {:?}",
                "hash.unlock 的 mode 只接受 keep 或 remove，得到 {:?}",
                other
            ));
        }
    };
    let yes = parse_yes("unlock", parsed.value("yes"))?;
    imp::unlock(remove, yes, imp::Style::Object, layout)?;
    Ok(Outcome::Done)
}

pub(super) fn verify(_parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let (text, code) = imp::verify(layout);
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
    use crate::model::Config;
    use std::fs;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("alias")).unwrap();
        let layout = PathLayout::from_dirs(root.to_path_buf(), root.join("alias"));
        (temp, layout)
    }

    fn call_lock(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed =
            crate::object::params::parse("cli.hash.lock", LOCK_PARAMS, &args(values))?;
        lock(&parsed, layout)
    }

    fn call_unlock(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed =
            crate::object::params::parse("cli.hash.unlock", UNLOCK_PARAMS, &args(values))?;
        unlock(&parsed, layout)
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
        for path in ["cli.hash.help", "cli.hash.status", "cli.hash.verify"] {
            let error = crate::object::params::parse(path, &[], &args(&["extra"]))
                .err()
                .unwrap();
            assert_eq!(error, format!("{path} takes no arguments, got \"extra\""));
        }
    }

    #[test]
    fn lock_mode_defaults_to_reuse_and_accepts_rebuild() {
        let parsed = crate::object::params::parse("cli.hash.lock", LOCK_PARAMS, &[]).unwrap();
        assert_eq!(parsed.value("mode"), "reuse");
        assert_eq!(parsed.value("yes"), "false");

        let (_temp, layout) = fixture();
        assert!(call_lock(&["reuse"], &layout).is_ok());
        assert!(call_lock(&["mode=rebuild", "yes=true"], &layout).is_ok());
        assert_eq!(
            call_lock(&["--new"], &layout).err().unwrap(),
            "hash.lock takes reuse or rebuild for mode, got \"--new\""
        );
    }

    #[test]
    fn unlock_mode_defaults_to_keep_and_accepts_remove() {
        let parsed =
            crate::object::params::parse("cli.hash.unlock", UNLOCK_PARAMS, &[]).unwrap();
        assert_eq!(parsed.value("mode"), "keep");
        assert_eq!(parsed.value("yes"), "false");

        let (_temp, layout) = fixture();
        assert!(call_unlock(&["mode=keep", "yes=true"], &layout).is_ok());
        assert!(call_unlock(&["remove", "1"], &layout).is_ok());
        assert_eq!(
            call_unlock(&["--rm"], &layout).err().unwrap(),
            "hash.unlock takes keep or remove for mode, got \"--rm\""
        );
    }

    #[test]
    fn yes_only_accepts_boolean_or_number_values() {
        let (_temp, layout) = fixture();
        assert_eq!(
            call_lock(&["rebuild", "maybe"], &layout).err().unwrap(),
            "hash.lock takes true, false, or a number for yes, got \"maybe\""
        );
        assert_eq!(
            call_unlock(&["remove", "--yes"], &layout).err().unwrap(),
            "hash.unlock takes true, false, or a number for yes, got \"--yes\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        assert_eq!(
            crate::object::params::parse(
                "cli.hash.lock",
                LOCK_PARAMS,
                &args(&["reuse", "true", "more"])
            )
            .err()
            .unwrap(),
            "cli.hash.lock takes at most 2 arguments (mode, yes), got extra \"more\""
        );
        assert_eq!(
            crate::object::params::parse(
                "cli.hash.unlock",
                UNLOCK_PARAMS,
                &args(&["keep", "true", "more"])
            )
            .err()
            .unwrap(),
            "cli.hash.unlock takes at most 2 arguments (mode, yes), got extra \"more\""
        );
    }

    #[test]
    fn hash_help_lists_five_functions_without_dynamic_status() {
        let text = strip_ansi(&help::render(&HASH));

        assert!(text.contains("hash.help()"), "{text}");
        assert!(text.contains("hash.status()"), "{text}");
        assert!(
            text.contains("hash.lock(mode: reuse | rebuild = reuse, yes: boolean = false)"),
            "{text}"
        );
        assert!(
            text.contains("hash.unlock(mode: keep | remove = keep, yes: boolean = false)"),
            "{text}"
        );
        assert!(text.contains("hash.verify()"), "{text}");
        assert!(!text.contains("Hash: unlocked"), "{text}");
        assert!(!text.contains("哈希:"), "{text}");
    }

    #[test]
    fn status_prints_the_current_lock_state_line() {
        let (_temp, layout) = fixture();
        let parsed = crate::object::params::parse("cli.hash.status", &[], &[]).unwrap();

        assert!(matches!(status(&parsed, &layout), Ok(Outcome::Done)));
        assert_eq!(
            strip_ansi(&report::hash_line(&layout)),
            "Hash: unlocked"
        );
    }

    #[test]
    fn lock_and_unlock_round_trip() {
        let (_temp, layout) = fixture();

        assert!(matches!(call_lock(&[], &layout), Ok(Outcome::Done)));
        assert!(Config::load(&layout.config_path()).lock_enabled());
        assert!(layout.lock_path().exists());

        let parsed = crate::object::params::parse("cli.hash.verify", &[], &[]).unwrap();
        assert!(matches!(verify(&parsed, &layout), Ok(Outcome::Done)));

        assert!(matches!(
            call_unlock(&["keep", "true"], &layout),
            Ok(Outcome::Done)
        ));
        assert!(!Config::load(&layout.config_path()).lock_enabled());
        assert!(layout.lock_path().exists());

        assert!(matches!(
            call_unlock(&["remove", "true"], &layout),
            Ok(Outcome::Done)
        ));
        assert!(!layout.lock_path().exists());
    }

    #[test]
    fn non_tty_unlock_hint_uses_object_arguments() {
        let (_temp, layout) = fixture();
        call_lock(&["rebuild", "true"], &layout).unwrap();

        let error = crate::builtin::file::prompt::test_support::with_non_tty(|| {
            call_unlock(&[], &layout).err().unwrap()
        });
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
    }
}
