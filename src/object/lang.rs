//! `cli.lang`：查看或设置界面语言，读写的就是配置里的 `lang` 项。
//!
//! 无参数打印当前存的值；带一个参数写入配置并像 `config set` 那样打印确认行。

use super::params::{Param, Parsed};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

const SETTING: &str = "lang";

pub(super) const PARAMS: &[Param] = &[Param::optional("code", "zh | en | auto")];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    match parsed.get("code") {
        None => {
            let value = read_value(layout)?;
            write_stdout(format!("{value}\n").as_bytes())?;
        }
        Some(code) => {
            let value = write_value(layout, code)?;
            eprintln!("{SETTING} = {value}");
        }
    }
    Ok(Outcome::Done)
}

/// 配置里存的裸值：`auto` / `zh` / `en`。
pub(super) fn read_value(layout: &PathLayout) -> Result<String, String> {
    super::setting::read(SETTING, layout)
}

/// 写入配置，返回规范化后的值；非法值由配置 schema 报错并列出可选项。
pub(super) fn write_value(layout: &PathLayout, code: &str) -> Result<String, String> {
    super::setting::write(SETTING, layout, code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn call(layout: &PathLayout, values: &[&str]) -> CommandResult {
        let owned: Vec<String> = values.iter().map(|s| s.to_string()).collect();
        let parsed = crate::object::params::parse("cli.lang", PARAMS, &owned)?;
        run(&parsed, layout)
    }

    #[test]
    fn missing_setting_reads_the_default_auto() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(read_value(&layout).unwrap(), "auto");
    }

    #[test]
    fn setting_writes_the_same_field_as_config() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(write_value(&layout, "zh").unwrap(), "zh");
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(layout.config_path()).unwrap()).unwrap();
        assert_eq!(saved["lang"], serde_json::json!("zh"));
        assert_eq!(read_value(&layout).unwrap(), "zh");
    }

    #[test]
    fn invalid_code_reports_the_allowed_values() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = write_value(&layout, "-h").unwrap_err();
        assert!(error.contains("Invalid value for lang"), "{error}");
        assert!(error.contains("Expected: auto, en, zh"), "{error}");
        assert!(!layout.config_path().exists());
    }

    #[test]
    fn too_many_arguments_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            call(&layout, &["zh", "en"]).err(),
            Some("cli.lang takes at most 1 argument (code), got extra \"en\"".to_string())
        );
    }

    #[test]
    fn help_flag_is_not_special_cased() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = call(&layout, &["-h"]).err().unwrap();
        assert!(error.contains("Expected: auto, en, zh"), "{error}");
    }

    #[test]
    fn named_code_argument_sets_the_language() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(call(&layout, &["code=zh"]).is_ok());
        assert_eq!(read_value(&layout).unwrap(), "zh");
    }
}
