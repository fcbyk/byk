//! `cli.lang`：查看或设置界面语言，读写的就是配置里的 `lang` 项。
//!
//! 无参数打印当前存的值；带一个参数写入配置并像 `config set` 那样打印确认行。

use std::path::Path;

use crate::i18n::tr;
use crate::model::config::schema::{Intent, resolve};
use crate::model::{Config, PathLayout};
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

const SETTING: &str = "lang";

pub(super) fn run(args: &[String], layout: &PathLayout) -> CommandResult {
    match args {
        [] => {
            let value = read_value(layout)?;
            write_stdout(format!("{value}\n").as_bytes())?;
        }
        [code] => {
            let value = write_value(layout, code)?;
            eprintln!("{SETTING} = {value}");
        }
        _ => {
            return Err(
                tr!("lang takes at most one argument", "lang 最多接受一个参数").to_string(),
            );
        }
    }
    Ok(Outcome::Done)
}

/// 配置里存的裸值：`auto` / `zh` / `en`。
pub(super) fn read_value(layout: &PathLayout) -> Result<String, String> {
    let target = resolve(SETTING, layout.domains(), Intent::Read)?;
    let config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let shown = config.shown(&target, layout.domains())?;
    print_warning(shown.warning.as_deref());
    Ok(shown.value)
}

/// 写入配置，返回规范化后的值；非法值由配置 schema 报错并列出可选项。
pub(super) fn write_value(layout: &PathLayout, code: &str) -> Result<String, String> {
    let target = resolve(SETTING, layout.domains(), Intent::Write { create: false })?;
    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let value = config.set(&target, code, layout.domains())?;
    save(&config, &layout.config_path())?;
    Ok(value)
}

fn save(config: &Config, path: &Path) -> Result<(), String> {
    config.check_writable()?;
    crate::utils::json::write_object(path, config.object())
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

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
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
            run(&args(&["zh", "en"]), &layout).err(),
            Some("lang takes at most one argument".to_string())
        );
    }

    #[test]
    fn help_flag_is_not_special_cased() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = run(&args(&["-h"]), &layout).err().unwrap();
        assert!(error.contains("Expected: auto, en, zh"), "{error}");
    }
}
