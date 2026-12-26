//! `cli.proxy` 对象的函数：`proxy.github` 读写配置的 `net.github` 项，行为同 `cli.lang`。

use super::params::{Param, Parsed};
use super::{PROXY, help};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

const SETTING: &str = "net.github";

pub(super) const GITHUB_PARAMS: &[Param] = &[Param::optional("mode", "direct | ghproxy")];

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(help::render(&PROXY).as_bytes())?;
    Ok(Outcome::Done)
}

/// 无参数打印当前值；带一个参数写入配置并打印确认行。
pub(super) fn github(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    match parsed.get("mode") {
        None => {
            let value = super::setting::read(SETTING, layout)?;
            write_stdout(format!("{value}\n").as_bytes())?;
        }
        Some(mode) => {
            let value = super::setting::write(SETTING, layout, mode)?;
            eprintln!("{SETTING} = {value}");
        }
    }
    Ok(Outcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    fn call(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed =
            crate::object::params::parse("cli.proxy.github", GITHUB_PARAMS, &args(values))?;
        github(&parsed, layout)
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
    fn missing_setting_reads_the_default_direct() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            super::super::setting::read(SETTING, &layout).unwrap(),
            "direct"
        );
    }

    #[test]
    fn writing_github_mode_persists_to_config() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(call(&["ghproxy"], &layout).is_ok());
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(layout.config_path()).unwrap()).unwrap();
        assert_eq!(saved["net"]["github"], serde_json::json!("ghproxy"));
        assert_eq!(
            super::super::setting::read(SETTING, &layout).unwrap(),
            "ghproxy"
        );
    }

    #[test]
    fn named_mode_argument_writes_the_same_field() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(call(&["mode=ghproxy"], &layout).is_ok());
        assert_eq!(
            super::super::setting::read(SETTING, &layout).unwrap(),
            "ghproxy"
        );
    }

    #[test]
    fn invalid_mode_reports_the_allowed_values() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = call(&["gh-proxy"], &layout).err().unwrap();
        assert!(error.contains("Invalid value for net.github"), "{error}");
        assert!(error.contains("Expected: direct, ghproxy"), "{error}");
        assert!(!layout.config_path().exists());
    }

    #[test]
    fn help_flag_is_not_special_cased() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = call(&["-h"], &layout).err().unwrap();
        assert!(error.contains("Expected: direct, ghproxy"), "{error}");
    }

    #[test]
    fn too_many_arguments_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            call(&["direct", "ghproxy"], &layout).err(),
            Some(
                "cli.proxy.github takes at most 1 argument (mode), got extra \"ghproxy\""
                    .to_string()
            )
        );
    }

    #[test]
    fn proxy_help_lists_help_and_github() {
        let text = strip_ansi(&help::render(&PROXY));

        assert!(text.contains("proxy.help()"), "{text}");
        assert!(
            text.contains("proxy.github(mode?: direct | ghproxy)"),
            "{text}"
        );
        assert!(
            text.contains("# mode: direct connects directly, ghproxy goes through the gh-proxy mirror (usable in mainland China)"),
            "{text}"
        );
    }

    #[test]
    fn proxy_help_rejects_arguments() {
        let error = crate::object::params::parse("cli.proxy.help", &[], &args(&["extra"]))
            .err()
            .unwrap();
        assert_eq!(error, "cli.proxy.help takes no arguments, got \"extra\"");
    }
}
