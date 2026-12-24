//! `byk -c lang`：查看或设置界面语言（`auto` / `en` / `zh`，默认 `auto`）。
//!
//! 只认这一个键，落在 `~/.byk/cli/byk.config.json`；裸调用打印生效值，
//! 接一个取值就写入，缺省与非法值的回落在 model 层。

use std::path::Path;

use colored::Colorize;

use crate::i18n::{Text, tr, trf};
use crate::model::config::LANG_VALUES;
use crate::model::{Config, PathLayout};
use crate::output::help::{help_flag_candidates, help_options};
use crate::output::table;
use crate::utils::io::write_stdout;
use crate::utils::json::write_object;

const USAGE: Text = Text::new(
    "byk -c lang [OPTIONS] [zh | en | auto]",
    "byk -c lang [选项] [zh | en | auto]",
);

/// 补全说明：本命令的开关与三个取值。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "-h" | "--help" => Some(tr!("Show this help", "显示此帮助")),
        "auto" => Some(tr!(
            "Follow the system locale (default)",
            "跟随系统 locale（默认）"
        )),
        "en" => Some(tr!("English", "英文")),
        "zh" => Some(tr!("Chinese", "中文")),
        _ => None,
    }
}

/// 补全候选：取值位补 `auto` / `en` / `zh`，`-` 开头补帮助开关；给过值就不再补。
pub(crate) fn complete(args: &[String], partial: &str) -> Vec<String> {
    if partial.starts_with('-') {
        return help_flag_candidates(partial);
    }
    if !args.is_empty() {
        return Vec::new();
    }
    LANG_VALUES
        .iter()
        .filter(|value| value.starts_with(partial))
        .map(|value| (*value).to_string())
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    match args {
        [] => show(layout),
        [flag] if flag == "-h" || flag == "--help" => write_stdout(help(layout).as_bytes()),
        [flag] if flag.starts_with('-') => Err(trf!(
            "Unknown option: {}\nHint: run `byk -c lang -h`",
            "未知选项：{}\n提示：运行 `byk -c lang -h`",
            flag
        )),
        [value] => set(layout, value),
        _ => Err(tr!(
            "lang takes at most one value (auto, en, zh)",
            "lang 只接受一个取值（auto、en、zh）"
        )
        .to_string()),
    }
}

fn show(layout: &PathLayout) -> Result<(), String> {
    let config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let shown = config.shown_lang();
    print_warning(shown.warning.as_deref());

    write_stdout(format!("{}\n", shown.value).as_bytes())
}

fn set(layout: &PathLayout, value: &str) -> Result<(), String> {
    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning());
    config.set_lang(value)?;
    save(&config, &layout.config_path())?;

    eprintln!("lang = {value}");
    Ok(())
}

fn save(config: &Config, path: &Path) -> Result<(), String> {
    config.check_writable()?;
    write_object(path, config.object())
}

fn help(layout: &PathLayout) -> String {
    let values: Vec<(String, &'static str)> = LANG_VALUES
        .iter()
        .map(|value| ((*value).to_string(), describe(value).unwrap_or("")))
        .collect();

    let mut output = String::from("\n");
    output.push_str(tr!(
        "Show or set the interface language (default: auto).\n\n",
        "查看或设置界面语言（默认：auto）。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n",
        tr!("FilePath:", "文件路径:").green().bold(),
        layout.config_path().display()
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &help_options()));
    output.push('\n');
    output.push_str(&table::section(tr!("Values:", "取值:"), &values));
    output.push('\n');
    output
}

fn print_warning(warning: Option<&str>) {
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("work"));
        (temp, layout)
    }

    fn read_config(layout: &PathLayout) -> serde_json::Value {
        let text = fs::read_to_string(layout.config_path()).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null)
    }

    #[test]
    fn bare_call_reads_and_value_sets_round_trip() {
        let (_temp, layout) = fixture();
        assert!(run(&[], &layout).is_ok());

        for value in ["zh", "en", "auto"] {
            assert!(run(&words(&[value]), &layout).is_ok());
            assert_eq!(read_config(&layout)["lang"], value);
            assert_eq!(
                Config::load(&layout.config_path()).shown_lang().value,
                value
            );
        }
    }

    #[test]
    fn setting_lang_keeps_other_keys() {
        let (_temp, layout) = fixture();
        fs::create_dir_all(layout.config_path().parent().unwrap()).unwrap();
        fs::write(
            layout.config_path(),
            r#"{"taps":{"demo":"/tmp/demo.byk.json"}}"#,
        )
        .unwrap();

        run(&words(&["zh"]), &layout).unwrap();

        let saved = read_config(&layout);
        assert_eq!(saved["lang"], "zh");
        assert_eq!(saved["taps"]["demo"], "/tmp/demo.byk.json");
    }

    #[test]
    fn invalid_values_and_extra_arguments_fail_without_writing() {
        let (_temp, layout) = fixture();

        let error = run(&words(&["fr"]), &layout).unwrap_err();
        assert!(error.contains("Invalid value for lang"), "{error}");
        assert!(run(&words(&["zh", "en"]), &layout).is_err());
        assert!(run(&words(&["--json"]), &layout).is_err());
        assert!(!layout.config_path().exists());
    }

    #[test]
    fn help_and_completion_offer_the_three_values() {
        let (_temp, layout) = fixture();

        let help = help(&layout);
        assert!(help.contains("byk -c lang [OPTIONS] [zh | en | auto]"));
        assert!(run(&words(&["-h"]), &layout).is_ok());

        assert_eq!(complete(&words(&[]), ""), vec!["auto", "en", "zh"]);
        assert_eq!(complete(&words(&[]), "e"), vec!["en"]);
        assert_eq!(complete(&words(&[]), "-"), vec!["--help", "-h"]);
        assert!(complete(&words(&["zh"]), "").is_empty());
    }
}
