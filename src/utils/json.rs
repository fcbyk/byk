//! 通用 JSON I/O：读取、pretty 序列化与写入。

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::i18n::trf;

/// pretty 序列化，不带结尾换行。
pub fn pretty<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value)
        .map_err(|e| trf!("Failed to encode JSON: {}", "编码 JSON 失败：{}", e))
}

/// pretty 序列化，并补一个结尾换行。
pub fn pretty_line<T: Serialize>(value: &T) -> Result<String, String> {
    let mut text = pretty(value)?;
    text.push('\n');
    Ok(text)
}

/// 原子写入：先写临时文件再改名，中途失败不会留下半截 JSON。
pub(crate) fn write_object(path: &Path, object: &Map<String, Value>) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(object).map_err(|e| {
        trf!(
            "Failed to render {}: {}",
            "生成 {} 失败：{}",
            path.display(),
            e
        )
    })?;
    text.push('\n');
    write_text_atomic(path, &text)
}

/// 文本原子写入；目标文件里要么是旧内容，要么是完整新内容。
pub(crate) fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| {
            trf!(
                "Failed to create {}: {}",
                "创建 {} 失败：{}",
                parent.display(),
                e
            )
        })?;
    }

    let temp = temp_path(path);
    fs::write(&temp, text).map_err(|e| {
        trf!(
            "Failed to write {}: {}",
            "写入 {} 失败：{}",
            temp.display(),
            e
        )
    })?;

    // Windows 的 rename 不能覆盖已存在的目标；配置文件丢了最多回默认值，
    // 不值得为它引入一次 Win32 调用，先删再改名即可。
    #[cfg(windows)]
    if path.exists() {
        let _ = fs::remove_file(path);
    }

    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        trf!(
            "Failed to write {}: {}",
            "写入 {} 失败：{}",
            path.display(),
            e
        )
    })
}

/// 同目录下的临时文件名：改名是原子的前提是两者在同一个文件系统上。
fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pretty_has_no_trailing_newline() {
        let text = pretty(&json!({"a": 1})).unwrap();
        assert_eq!(text, "{\n  \"a\": 1\n}");
    }

    #[test]
    fn pretty_line_adds_one_newline() {
        let text = pretty_line(&json!({"a": 1})).unwrap();
        assert_eq!(text, "{\n  \"a\": 1\n}\n");
    }

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn write_creates_the_parent_directory() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(".byk").join("config.json");

        write_object(&path, &object(json!({"ui": {"banner": "never"}}))).unwrap();

        assert!(path.exists());
    }

    #[test]
    fn write_round_trips_and_keeps_unknown_keys() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        fs::write(&path, r#"{"ui":{"banner":"auto"},"future.key":"keep me"}"#).unwrap();

        let before: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let mut map = object(before);
        map.insert("ui".into(), json!({"theme": "dark"}));
        write_object(&path, &map).unwrap();

        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["ui"]["theme"], json!("dark"));
        assert_eq!(after["future.key"], json!("keep me"));
    }

    #[test]
    fn write_leaves_no_temp_file_behind() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");

        write_object(&path, &object(json!({"ui": {"banner": "always"}}))).unwrap();

        assert!(!temp_path(&path).exists());
    }

    #[test]
    fn written_file_ends_with_a_newline() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");

        write_object(&path, &object(json!({"ui": {"banner": "always"}}))).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("}\n"), "{text:?}");
    }
}
