//! 别名文件的 YAML I/O：读取、pretty 序列化与写入。

use std::fs;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::i18n::trf;

/// 读取并解析一个 YAML 文件。
pub fn read_value(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| {
        trf!(
            "Failed to read {}: {}",
            "读取 {} 失败：{}",
            path.display(),
            e
        )
    })?;
    parse_str(&text).map_err(|e| {
        trf!(
            "Failed to parse {}: {}",
            "解析 {} 失败：{}",
            path.display(),
            e
        )
    })
}

/// 从文本解析一个 YAML 文档。
pub fn parse_str<T: DeserializeOwned>(text: &str) -> Result<T, serde_yaml::Error> {
    serde_yaml::from_str(text)
}

/// 从字节解析一个 YAML 文档。
pub fn parse_slice<T: DeserializeOwned>(data: &[u8]) -> Result<T, serde_yaml::Error> {
    serde_yaml::from_slice(data)
}

/// pretty 序列化，带一个结尾换行。
pub fn pretty_line<T: Serialize>(value: &T) -> Result<String, String> {
    let mut text = serde_yaml::to_string(value)
        .map_err(|e| trf!("Failed to encode YAML: {}", "编码 YAML 失败：{}", e))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

/// pretty 序列化并写入文件。
pub fn write_value<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    write_text(path, &pretty_line(value)?)
}

/// 原样写入文本。
pub fn write_text(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| {
        trf!(
            "Failed to write {}: {}",
            "写入 {} 失败：{}",
            path.display(),
            e
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pretty_line_roundtrips_a_mapping() {
        let value = json!({"build": "echo hi", "web": {"$cmd": "echo web"}});
        let text = pretty_line(&value).unwrap();

        assert!(text.ends_with('\n'));
        assert!(!text.starts_with("---"), "{text:?}");
        assert_eq!(parse_str::<Value>(&text).unwrap(), value);
    }

    #[test]
    fn empty_map_is_braces() {
        assert_eq!(pretty_line(&json!({})).unwrap(), "{}\n");
    }

    #[test]
    fn pretty_line_roundtrips_a_scalar() {
        let value = json!("shared.byk.yml");
        let text = pretty_line(&value).unwrap();

        assert!(text.ends_with('\n'));
        assert_eq!(parse_str::<Value>(&text).unwrap(), value);
    }

    #[test]
    fn write_value_roundtrips() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("x.byk.yml");
        let value = json!({"build": "echo hi"});

        write_value(&path, &value).unwrap();

        assert_eq!(read_value(&path).unwrap(), value);
    }
}
