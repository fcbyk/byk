//! `cli.proxy` 对象的函数：`proxy.github` 读写配置的 `net.github` 项，行为同 `cli.lang`。

use super::{PROXY, help};
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

const SETTING: &str = "net.github";

pub(super) fn help(args: &[String], _layout: &PathLayout) -> CommandResult {
    if let Some(extra) = args.first() {
        return Err(trf!(
            "`proxy.help` takes no arguments, got {:?}",
            "`proxy.help` 不接受参数，多出 {:?}",
            extra
        ));
    }
    write_stdout(help::render(&PROXY).as_bytes())?;
    Ok(Outcome::Done)
}

/// 无参数打印当前值；带一个参数写入配置并打印确认行。
pub(super) fn github(args: &[String], layout: &PathLayout) -> CommandResult {
    match args {
        [] => {
            let value = super::setting::read(SETTING, layout)?;
            write_stdout(format!("{value}\n").as_bytes())?;
        }
        [mode] => {
            let value = super::setting::write(SETTING, layout, mode)?;
            eprintln!("{SETTING} = {value}");
        }
        _ => {
            return Err(trf!(
                "proxy.github takes at most one argument",
                "proxy.github 最多接受一个参数"
            ));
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

        assert_eq!(super::super::setting::read(SETTING, &layout).unwrap(), "direct");
    }

    #[test]
    fn writing_github_mode_persists_to_config() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(github(&args(&["ghproxy"]), &layout).is_ok());
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(layout.config_path()).unwrap()).unwrap();
        assert_eq!(saved["net"]["github"], serde_json::json!("ghproxy"));
        assert_eq!(super::super::setting::read(SETTING, &layout).unwrap(), "ghproxy");
    }

    #[test]
    fn invalid_mode_reports_the_allowed_values() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = github(&args(&["gh-proxy"]), &layout).err().unwrap();
        assert!(error.contains("Invalid value for net.github"), "{error}");
        assert!(error.contains("Expected: direct, ghproxy"), "{error}");
        assert!(!layout.config_path().exists());
    }

    #[test]
    fn help_flag_is_not_special_cased() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = github(&args(&["-h"]), &layout).err().unwrap();
        assert!(error.contains("Expected: direct, ghproxy"), "{error}");
    }

    #[test]
    fn too_many_arguments_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            github(&args(&["direct", "ghproxy"]), &layout).err(),
            Some("proxy.github takes at most one argument".to_string())
        );
    }

    #[test]
    fn proxy_help_lists_help_and_github() {
        let text = strip_ansi(&help::render(&PROXY));

        assert!(text.contains("proxy.help()"), "{text}");
        assert!(text.contains("proxy.github(mode?: direct | ghproxy)"), "{text}");
        assert!(
            text.contains("# mode: direct connects directly, ghproxy goes through the gh-proxy mirror (usable in mainland China)"),
            "{text}"
        );
    }

    #[test]
    fn proxy_help_rejects_arguments() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = help(&args(&["extra"]), &layout).err().unwrap();
        assert_eq!(error, "`proxy.help` takes no arguments, got \"extra\"");
    }
}
