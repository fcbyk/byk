//! `cli.alias.base`：查看或设置合并空间的别名基础目录，读写配置里的 `alias.base` 项。
//!
//! 无参数打印当前生效的目录；带参数校验并写入配置，打印确认行。与 `cli.lang` 同形。

use std::path::Path;

use super::params::{Param, Parsed};
use crate::i18n::trf;
use crate::model::{ALIAS_BASE_SETTING, PathLayout};
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;
use crate::utils::path::{clean_path, expand_home};

pub(super) const PARAMS: &[Param] = &[Param::optional("path", "string")];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    match parsed.get("path") {
        None => {
            let value = read_value(layout);
            write_stdout(format!("{value}\n").as_bytes())?;
        }
        Some(path) => {
            let value = write_value(layout, path)?;
            eprintln!("base = {value}");
        }
    }
    Ok(Outcome::Done)
}

fn read_value(layout: &PathLayout) -> String {
    path_text(&layout.alias_dir())
}

/// 校验并写入基础目录；目录必须已存在，相对路径按当前目录转成绝对路径保存。
fn write_value(layout: &PathLayout, raw: &str) -> Result<String, String> {
    let normalized = normalize_base(raw)?;
    super::setting::write(ALIAS_BASE_SETTING, layout, &normalized)
}

fn normalize_base(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err(trf!("path must not be empty", "路径不能为空").to_string());
    }
    let expanded = expand_home(raw);
    let absolute = if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir()
            .map_err(|e| {
                trf!(
                    "cannot read current directory: {}",
                    "无法读取当前目录：{}",
                    e
                )
            })?
            .join(expanded)
    };
    let cleaned = clean_path(&absolute);

    let metadata = std::fs::metadata(&cleaned).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => trf!(
            "directory not found: {}",
            "目录不存在：{}",
            cleaned.display()
        ),
        _ => trf!(
            "cannot access directory {}: {}",
            "无法访问目录 {}：{}",
            cleaned.display(),
            e
        ),
    })?;
    if !metadata.is_dir() {
        return Err(trf!(
            "not a directory: {}",
            "不是目录：{}",
            cleaned.display()
        ));
    }
    Ok(path_text(&cleaned))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    #[test]
    fn getter_reports_the_effective_directory() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        assert_eq!(read_value(&layout), path_text(&temp.path().join("alias")));
    }

    #[test]
    fn setter_writes_the_absolute_base_to_config() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let target = temp.path().join("custom");
        fs::create_dir_all(&target).unwrap();

        let written = write_value(&layout, target.to_str().unwrap()).unwrap();
        assert_eq!(written, path_text(&target));

        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(layout.config_path()).unwrap()).unwrap();
        assert_eq!(
            saved["alias"]["base"],
            serde_json::json!(path_text(&target))
        );
    }

    #[test]
    fn setter_cleans_dots_in_the_path() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let nested = temp.path().join("a").join("b");
        fs::create_dir_all(&nested).unwrap();

        let raw = format!("{}/a/../a/./b", temp.path().display());
        assert_eq!(write_value(&layout, &raw).unwrap(), path_text(&nested));
    }

    #[test]
    fn setter_rejects_empty_missing_and_files() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(
            write_value(&layout, "")
                .unwrap_err()
                .contains("path must not be empty")
        );

        let missing = temp.path().join("missing");
        assert!(
            write_value(&layout, missing.to_str().unwrap())
                .unwrap_err()
                .contains("directory not found")
        );

        let file = temp.path().join("file.txt");
        fs::write(&file, "x").unwrap();
        assert!(
            write_value(&layout, file.to_str().unwrap())
                .unwrap_err()
                .contains("not a directory")
        );
        assert!(!layout.config_path().exists());
    }
}
