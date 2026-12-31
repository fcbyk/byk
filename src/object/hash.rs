//! `alias.hash` 对象的函数：参数校验后转发到共享核心。

use std::path::PathBuf;

use super::params::{Param, Parsed};
use super::{HASH, help, parse_bool};
use crate::i18n::trf;
use crate::integrity::lock as imp;
use crate::integrity::report;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const PATH_ONLY_PARAMS: &[Param] = &[Param::optional("path", "string")];
pub(super) const UPDATE_PARAMS: &[Param] = &[
    Param::optional("path", "string"),
    Param::with_default("yes", "boolean", "false"),
];
pub(super) const REMOVE_PARAMS: &[Param] = &[
    Param::optional("path", "string"),
    Param::with_default("yes", "boolean", "false"),
];

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    let note = trf!(
        "Hash operations default to the alias directory (configured by alias.dir); pass path to target another directory",
        "哈希操作默认作用于别名目录（由 alias.dir 配置）；传 path 可指定其他目录"
    );
    write_stdout(help::render_with_note(&HASH, &note).as_bytes())?;
    Ok(Outcome::Done)
}

/// 目标目录：省略 `path` 取别名目录，与 `alias.check` / `alias.paths` 同规则。
fn target_dir(path: Option<&str>, layout: &PathLayout) -> Result<PathBuf, String> {
    match path {
        None => Ok(layout.alias_dir()),
        Some(_) => {
            let target = crate::output::paths::alias_target(path, &layout.alias_dir())?;
            crate::resolve::resolve_alias_dir(&target)
        }
    }
}

/// 打印一个目录的当前锁状态一行；判断有没有问题用 `hash.verify`。
pub(super) fn status(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let dir = target_dir(parsed.get("path"), layout)?;
    write_stdout(format!("{}\n", report::hash_line(&dir)).as_bytes())?;
    Ok(Outcome::Done)
}

/// 在目标目录创建锁文件；没有别名文件或已有锁时报错。
pub(super) fn lock(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let dir = target_dir(parsed.get("path"), layout)?;
    imp::lock(&dir)?;
    Ok(Outcome::Done)
}

/// `yes`：按当前别名文件整体重建锁文件；没有锁文件时拒绝。
pub(super) fn update(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let yes = parse_yes("update", parsed.value("yes"))?;
    let dir = target_dir(parsed.get("path"), layout)?;
    imp::update(yes, &dir)?;
    Ok(Outcome::Done)
}

/// `yes`：删除锁文件。
pub(super) fn remove(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let yes = parse_yes("remove", parsed.value("yes"))?;
    let dir = target_dir(parsed.get("path"), layout)?;
    imp::remove(yes, &dir)?;
    Ok(Outcome::Done)
}

pub(super) fn verify(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let dir = target_dir(parsed.get("path"), layout)?;
    let (text, code) = imp::verify(&dir);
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
    use crate::utils::path::canonical;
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
        let parsed =
            crate::object::params::parse("cli.alias.hash.lock", PATH_ONLY_PARAMS, &args(values))?;
        lock(&parsed, layout)
    }

    fn call_update(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed =
            crate::object::params::parse("cli.alias.hash.update", UPDATE_PARAMS, &args(values))?;
        update(&parsed, layout)
    }

    fn call_remove(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed =
            crate::object::params::parse("cli.alias.hash.remove", REMOVE_PARAMS, &args(values))?;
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
        let error = crate::object::params::parse("cli.alias.hash.help", &[], &args(&["extra"]))
            .err()
            .unwrap();
        assert_eq!(
            error,
            "cli.alias.hash.help takes no arguments, got \"extra\""
        );
    }

    #[test]
    fn path_defaults_to_none_and_yes_defaults_to_false() {
        let parsed =
            crate::object::params::parse("cli.alias.hash.update", UPDATE_PARAMS, &[]).unwrap();
        assert_eq!(parsed.get("path"), None);
        assert_eq!(parsed.value("yes"), "false");

        let parsed =
            crate::object::params::parse("cli.alias.hash.update", UPDATE_PARAMS, &args(&["./dir"]))
                .unwrap();
        assert_eq!(parsed.get("path"), Some("./dir"));
        assert_eq!(parsed.value("yes"), "false");

        let parsed = crate::object::params::parse(
            "cli.alias.hash.update",
            UPDATE_PARAMS,
            &args(&["./dir", "true"]),
        )
        .unwrap();
        assert_eq!(parsed.get("path"), Some("./dir"));
        assert_eq!(parsed.value("yes"), "true");

        let parsed = crate::object::params::parse(
            "cli.alias.hash.update",
            UPDATE_PARAMS,
            &args(&["yes=true"]),
        )
        .unwrap();
        assert_eq!(parsed.get("path"), None);
        assert_eq!(parsed.value("yes"), "true");

        let parsed =
            crate::object::params::parse("cli.alias.hash.remove", REMOVE_PARAMS, &[]).unwrap();
        assert_eq!(parsed.get("path"), None);
        assert_eq!(parsed.value("yes"), "false");
    }

    #[test]
    fn yes_only_accepts_boolean_or_number_values() {
        let (_temp, layout) = fixture();
        assert_eq!(
            call_update(&["yes=maybe"], &layout).err().unwrap(),
            "hash.update takes true, false, or a number for yes, got \"maybe\""
        );
        assert_eq!(
            call_remove(&["yes=--yes"], &layout).err().unwrap(),
            "hash.remove takes true, false, or a number for yes, got \"--yes\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        assert_eq!(
            crate::object::params::parse(
                "cli.alias.hash.update",
                UPDATE_PARAMS,
                &args(&["/tmp", "true", "more"])
            )
            .err()
            .unwrap(),
            "cli.alias.hash.update takes at most 2 arguments (path, yes), got extra \"more\""
        );
        assert_eq!(
            crate::object::params::parse(
                "cli.alias.hash.remove",
                REMOVE_PARAMS,
                &args(&["/tmp", "true", "more"])
            )
            .err()
            .unwrap(),
            "cli.alias.hash.remove takes at most 2 arguments (path, yes), got extra \"more\""
        );
    }

    #[test]
    fn target_dir_accepts_a_directory_or_a_file_and_rejects_missing_paths() {
        let (_temp, layout) = fixture();
        let other = layout.alias_dir().parent().unwrap().join("other");
        fs::create_dir_all(&other).unwrap();
        let file = other.join("ops.byk.json");
        fs::write(&file, r#"{"build":"echo hi"}"#).unwrap();
        let canonical_other = canonical(&other);

        assert_eq!(target_dir(None, &layout).unwrap(), layout.alias_dir());
        assert_eq!(
            target_dir(Some(""), &layout).unwrap_err(),
            "path must not be empty"
        );
        assert_eq!(
            target_dir(Some(other.to_str().unwrap()), &layout).unwrap(),
            canonical_other
        );
        assert_eq!(
            target_dir(Some(file.to_str().unwrap()), &layout).unwrap(),
            canonical_other
        );
        let missing = other.join("missing");
        assert_eq!(
            target_dir(Some(missing.to_str().unwrap()), &layout).unwrap_err(),
            format!("path not found: {}", missing.display())
        );
    }

    #[test]
    fn hash_help_lists_six_functions_without_dynamic_status() {
        let text = strip_ansi(&help::render_with_note(
            &HASH,
            &trf!(
                "Hash operations default to the alias directory (configured by alias.dir); pass path to target another directory",
                "哈希操作默认作用于别名目录（由 alias.dir 配置）；传 path 可指定其他目录"
            ),
        ));

        assert!(
            text.starts_with("# Hash operations default to the alias directory"),
            "{text}"
        );
        assert!(text.contains("alias directory"), "{text}");
        assert!(text.contains("hash.help()"), "{text}");
        assert!(text.contains("hash.status(path?: string)"), "{text}");
        assert!(text.contains("hash.lock(path?: string)"), "{text}");
        assert!(
            text.contains("hash.update(path?: string, yes: boolean = false)"),
            "{text}"
        );
        assert!(
            text.contains("hash.remove(path?: string, yes: boolean = false)"),
            "{text}"
        );
        assert!(text.contains("hash.verify(path?: string)"), "{text}");
        assert!(!text.contains("hash.unlock"), "{text}");
        assert!(!text.contains("Hash: unlocked"), "{text}");
        assert!(!text.contains("哈希:"), "{text}");
    }

    #[test]
    fn status_prints_the_current_lock_state_line() {
        let (_temp, layout) = fixture();
        let parsed =
            crate::object::params::parse("cli.alias.hash.status", PATH_ONLY_PARAMS, &[]).unwrap();

        assert!(matches!(status(&parsed, &layout), Ok(Outcome::Done)));
        assert_eq!(
            strip_ansi(&report::hash_line(&layout.alias_dir())),
            "Hash: unlocked"
        );
    }

    #[test]
    fn lock_update_remove_round_trip() {
        let (_temp, layout) = fixture();
        let lock_path = crate::integrity::lock_path(&layout.alias_dir());

        assert!(matches!(call_lock(&[], &layout), Ok(Outcome::Done)));
        assert!(lock_path.exists());
        assert!(strip_ansi(&report::hash_line(&layout.alias_dir())).starts_with("Hash: locked "));

        let parsed =
            crate::object::params::parse("cli.alias.hash.verify", PATH_ONLY_PARAMS, &[]).unwrap();
        assert!(matches!(verify(&parsed, &layout), Ok(Outcome::Done)));

        assert!(matches!(
            call_update(&["yes=true"], &layout),
            Ok(Outcome::Done)
        ));
        assert!(matches!(
            call_remove(&["yes=true"], &layout),
            Ok(Outcome::Done)
        ));
        assert!(!lock_path.exists());
        assert_eq!(
            strip_ansi(&report::hash_line(&layout.alias_dir())),
            "Hash: unlocked"
        );
    }

    #[test]
    fn lock_lifecycle_targets_an_explicit_directory() {
        let (_temp, layout) = fixture();
        let other = layout.alias_dir().parent().unwrap().join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("ops.byk.json"), r#"{"build":"echo hi"}"#).unwrap();
        let dir_arg = other.to_str().unwrap();
        let other_lock = crate::integrity::lock_path(&canonical(&other));
        let base_lock = crate::integrity::lock_path(&layout.alias_dir());

        assert!(matches!(call_lock(&[dir_arg], &layout), Ok(Outcome::Done)));
        assert!(other_lock.exists());
        assert!(!base_lock.exists());
        assert_eq!(
            strip_ansi(&report::hash_line(&layout.alias_dir())),
            "Hash: unlocked"
        );

        let parsed = crate::object::params::parse(
            "cli.alias.hash.verify",
            PATH_ONLY_PARAMS,
            &args(&[dir_arg]),
        )
        .unwrap();
        assert!(matches!(verify(&parsed, &layout), Ok(Outcome::Done)));

        fs::write(other.join("ops.byk.json"), r#"{"build":"echo changed"}"#).unwrap();
        let parsed = crate::object::params::parse(
            "cli.alias.hash.verify",
            PATH_ONLY_PARAMS,
            &args(&[dir_arg]),
        )
        .unwrap();
        assert!(matches!(verify(&parsed, &layout), Ok(Outcome::Exit(1))));

        assert!(matches!(
            call_update(&[dir_arg, "true"], &layout),
            Ok(Outcome::Done)
        ));
        let parsed = crate::object::params::parse(
            "cli.alias.hash.verify",
            PATH_ONLY_PARAMS,
            &args(&[dir_arg]),
        )
        .unwrap();
        assert!(matches!(verify(&parsed, &layout), Ok(Outcome::Done)));

        assert!(matches!(
            call_remove(&[dir_arg, "true"], &layout),
            Ok(Outcome::Done)
        ));
        assert!(!other_lock.exists());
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
