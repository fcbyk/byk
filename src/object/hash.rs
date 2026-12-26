//! `cli.hash` 对象的函数：参数校验后转发到内置 hash 实现，旧 `-c hash` 行为不变。

use super::{HASH, help, parse_bool};
use crate::builtin::hash as imp;
use crate::i18n::trf;
use crate::integrity::report;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) fn help(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("help", args)?;
    write_stdout(help::render(&HASH).as_bytes())?;
    Ok(Outcome::Done)
}

/// 只打印当前锁状态一行；判断有没有问题用 `hash.verify`。
pub(super) fn status(args: &[String], layout: &PathLayout) -> CommandResult {
    no_args("status", args)?;
    write_stdout(format!("{}\n", report::hash_line(layout)).as_bytes())?;
    Ok(Outcome::Done)
}

/// `mode [yes]`：`reuse`（默认）沿用现有锁文件，`rebuild` 按当前文件重建。
pub(super) fn lock(args: &[String], layout: &PathLayout) -> CommandResult {
    let (rebuild, yes) = parse_lock(args)?;
    imp::lock(rebuild, yes, imp::Style::Object, layout)?;
    Ok(Outcome::Done)
}

/// `mode [yes]`：`keep`（默认）保留锁文件，`remove` 同时删除锁文件。
pub(super) fn unlock(args: &[String], layout: &PathLayout) -> CommandResult {
    let (remove, yes) = parse_unlock(args)?;
    imp::unlock(remove, yes, imp::Style::Object, layout)?;
    Ok(Outcome::Done)
}

pub(super) fn verify(args: &[String], layout: &PathLayout) -> CommandResult {
    no_args("verify", args)?;
    let (text, code) = imp::verify(layout);
    write_stdout(text.as_bytes())?;
    Ok(Outcome::from_code(code))
}

fn parse_lock(args: &[String]) -> Result<(bool, bool), String> {
    let (mode, yes) = split_args("lock", args)?;
    let rebuild = match mode {
        None | Some("reuse") => false,
        Some("rebuild") => true,
        Some(other) => {
            return Err(trf!(
                "hash.lock takes reuse or rebuild for mode, got {:?}",
                "hash.lock 的 mode 只接受 reuse 或 rebuild，得到 {:?}",
                other
            ));
        }
    };
    Ok((rebuild, yes))
}

fn parse_unlock(args: &[String]) -> Result<(bool, bool), String> {
    let (mode, yes) = split_args("unlock", args)?;
    let remove = match mode {
        None | Some("keep") => false,
        Some("remove") => true,
        Some(other) => {
            return Err(trf!(
                "hash.unlock takes keep or remove for mode, got {:?}",
                "hash.unlock 的 mode 只接受 keep 或 remove，得到 {:?}",
                other
            ));
        }
    };
    Ok((remove, yes))
}

/// 前两个位置参数是 `mode`、`yes`；多余参数优先报错。
fn split_args<'a>(name: &str, args: &'a [String]) -> Result<(Option<&'a str>, bool), String> {
    let (mode, rest): (Option<&str>, &[String]) = match args.split_first() {
        Some((mode, rest)) => (Some(mode.as_str()), rest),
        None => (None, &[]),
    };
    if let Some(extra) = rest.get(1) {
        return Err(trf!(
            "hash.{} takes at most two arguments (mode, yes), got extra {:?}",
            "hash.{} 最多接受两个参数（mode、yes），多出 {:?}",
            name,
            extra
        ));
    }
    let yes = match rest.first() {
        None => false,
        Some(token) => match parse_bool(token) {
            Some(value) => value,
            None => {
                return Err(trf!(
                    "hash.{} takes true, false, or a number for yes, got {:?}",
                    "hash.{} 的 yes 只接受 true、false 或数字，得到 {:?}",
                    name,
                    token
                ));
            }
        },
    };
    Ok((mode, yes))
}

fn no_args(name: &str, args: &[String]) -> Result<(), String> {
    match args.first() {
        Some(extra) => Err(trf!(
            "`hash.{}` takes no arguments, got {:?}",
            "`hash.{}` 不接受参数，多出 {:?}",
            name,
            extra
        )),
        None => Ok(()),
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
        let (_temp, layout) = fixture();
        for (name, run) in [
            ("help", help as fn(&[String], &PathLayout) -> CommandResult),
            ("status", status),
            ("verify", verify),
        ] {
            let error = run(&args(&["extra"]), &layout).err().unwrap();
            assert_eq!(
                error,
                format!("`hash.{name}` takes no arguments, got \"extra\"")
            );
        }
    }

    #[test]
    fn lock_mode_defaults_to_reuse_and_accepts_rebuild() {
        assert_eq!(parse_lock(&[]).unwrap(), (false, false));
        assert_eq!(parse_lock(&args(&["reuse"])).unwrap(), (false, false));
        assert_eq!(parse_lock(&args(&["rebuild"])).unwrap(), (true, false));
        assert_eq!(parse_lock(&args(&["rebuild", "true"])).unwrap(), (true, true));
        assert_eq!(parse_lock(&args(&["reuse", "0"])).unwrap(), (false, false));
        assert_eq!(
            parse_lock(&args(&["--new"])).unwrap_err(),
            "hash.lock takes reuse or rebuild for mode, got \"--new\""
        );
    }

    #[test]
    fn unlock_mode_defaults_to_keep_and_accepts_remove() {
        assert_eq!(parse_unlock(&[]).unwrap(), (false, false));
        assert_eq!(parse_unlock(&args(&["keep"])).unwrap(), (false, false));
        assert_eq!(parse_unlock(&args(&["remove"])).unwrap(), (true, false));
        assert_eq!(
            parse_unlock(&args(&["remove", "1"])).unwrap(),
            (true, true)
        );
        assert_eq!(
            parse_unlock(&args(&["--rm"])).unwrap_err(),
            "hash.unlock takes keep or remove for mode, got \"--rm\""
        );
    }

    #[test]
    fn yes_only_accepts_boolean_or_number_values() {
        assert_eq!(
            parse_lock(&args(&["rebuild", "maybe"])).unwrap_err(),
            "hash.lock takes true, false, or a number for yes, got \"maybe\""
        );
        assert_eq!(
            parse_unlock(&args(&["remove", "--yes"])).unwrap_err(),
            "hash.unlock takes true, false, or a number for yes, got \"--yes\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        assert_eq!(
            parse_lock(&args(&["reuse", "true", "more"])).unwrap_err(),
            "hash.lock takes at most two arguments (mode, yes), got extra \"more\""
        );
        assert_eq!(
            parse_unlock(&args(&["keep", "true", "more"])).unwrap_err(),
            "hash.unlock takes at most two arguments (mode, yes), got extra \"more\""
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

        assert!(matches!(status(&[], &layout), Ok(Outcome::Done)));
        assert_eq!(
            strip_ansi(&report::hash_line(&layout)),
            "Hash: unlocked"
        );
    }

    #[test]
    fn lock_and_unlock_round_trip() {
        let (_temp, layout) = fixture();

        assert!(matches!(lock(&[], &layout), Ok(Outcome::Done)));
        assert!(Config::load(&layout.config_path()).lock_enabled());
        assert!(layout.lock_path().exists());
        assert!(matches!(verify(&[], &layout), Ok(Outcome::Done)));

        assert!(matches!(
            unlock(&args(&["keep", "true"]), &layout),
            Ok(Outcome::Done)
        ));
        assert!(!Config::load(&layout.config_path()).lock_enabled());
        assert!(layout.lock_path().exists());

        assert!(matches!(
            unlock(&args(&["remove", "true"]), &layout),
            Ok(Outcome::Done)
        ));
        assert!(!layout.lock_path().exists());
    }

    #[test]
    fn non_tty_unlock_hint_uses_object_arguments() {
        let (_temp, layout) = fixture();
        lock(&args(&["rebuild", "true"]), &layout).unwrap();

        let error = crate::builtin::file::prompt::test_support::with_non_tty(|| {
            unlock(&[], &layout).err().unwrap()
        });
        assert!(
            error.contains("without confirmation; pass true for yes"),
            "{error}"
        );
    }
}
