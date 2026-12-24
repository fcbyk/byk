//! tap 注册表：`byk.config.json` 里的 `taps` 字段（name → 别名文件的绝对路径）。
//!
//! 一个 tap 就是一个已注册的别名文件；只有 tap 过的文件才进合并空间。
//! 注册表只记名字与路径，不复制文件；读写都走整份设置文件，
//! 其余键原样保留。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::config::Config;
use crate::i18n::trf;
use crate::utils::json::write_object;

/// 配置文件里的 tap 字段名。
const TAPS_KEY: &str = "taps";

/// 读出全部 tap：name → 路径，按 name 排序；手写坏的条目跳过。
pub(crate) fn load(config_path: &Path) -> BTreeMap<String, PathBuf> {
    let config = Config::load(config_path);
    let Some(Value::Object(taps)) = config.object().get(TAPS_KEY) else {
        return BTreeMap::new();
    };
    taps.iter()
        .filter_map(|(name, value)| {
            let path = value.as_str()?;
            Some((name.clone(), PathBuf::from(path)))
        })
        .collect()
}

/// 注册或更新一个 tap；配置文件读不懂时拒绝写回。
pub(crate) fn set(config_path: &Path, name: &str, path: &Path) -> Result<(), String> {
    let mut config = Config::load(config_path);
    config.check_writable()?;

    let taps = taps_mut(config.object_mut()).ok_or_else(|| taps_not_object(config_path))?;
    taps.insert(name.to_string(), Value::String(path.display().to_string()));

    write_object(config_path, config.object())
}

/// 注销一个 tap；返回注销前是否真的存在。
pub(crate) fn remove(config_path: &Path, name: &str) -> Result<bool, String> {
    let mut config = Config::load(config_path);
    config.check_writable()?;

    let Some(taps) = taps_mut(config.object_mut()) else {
        return Ok(false);
    };
    let removed = taps.remove(name).is_some();
    if removed {
        if taps.is_empty() {
            config.object_mut().remove(TAPS_KEY);
        }
        write_object(config_path, config.object())?;
    }
    Ok(removed)
}

/// `taps` 字段的可变访问；字段缺失时补一个空对象。
fn taps_mut(object: &mut Map<String, Value>) -> Option<&mut Map<String, Value>> {
    object
        .entry(TAPS_KEY)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
}

fn taps_not_object(config_path: &Path) -> String {
    trf!(
        "\"taps\" must be a JSON object in {}; fix it first",
        "\"taps\" 在 {} 里必须是 JSON 对象；请先修好它",
        config_path.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn write_config(path: &Path, value: Value) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_object(path, &value.as_object().cloned().unwrap()).unwrap();
    }

    fn read_config(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn missing_file_yields_no_taps() {
        let temp = tempfile::tempdir().unwrap();
        assert!(load(&temp.path().join("cli").join("byk.config.json")).is_empty());
    }

    #[test]
    fn set_writes_the_absolute_path_and_keeps_other_keys() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cli").join("byk.config.json");
        write_config(&path, json!({"lang": "zh"}));

        set(&path, "hello", Path::new("/tmp/hello.byk.json")).unwrap();

        assert_eq!(
            read_config(&path),
            json!({"lang": "zh", "taps": {"hello": "/tmp/hello.byk.json"}})
        );
        assert_eq!(
            load(&path).get("hello").map(|p| p.display().to_string()),
            Some("/tmp/hello.byk.json".into())
        );
    }

    #[test]
    fn set_overwrites_an_existing_name() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cli").join("byk.config.json");

        set(&path, "hello", Path::new("/tmp/old.byk.json")).unwrap();
        set(&path, "hello", Path::new("/tmp/new.byk.json")).unwrap();

        assert_eq!(
            load(&path).get("hello").map(|p| p.display().to_string()),
            Some("/tmp/new.byk.json".into())
        );
    }

    #[test]
    fn remove_drops_the_entry_and_prunes_the_empty_group() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cli").join("byk.config.json");
        write_config(&path, json!({"lang": "zh"}));
        set(&path, "hello", Path::new("/tmp/hello.byk.json")).unwrap();

        assert!(remove(&path, "hello").unwrap());
        assert!(!remove(&path, "hello").unwrap(), "二次注销应返回不存在");
        assert_eq!(read_config(&path), json!({"lang": "zh"}));
    }

    #[test]
    fn load_skips_handwritten_bad_entries() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cli").join("byk.config.json");
        write_config(
            &path,
            json!({"taps": {"good": "/tmp/g.byk.json", "bad": 42, "worse": null}}),
        );

        let taps = load(&path);
        assert_eq!(taps.len(), 1);
        assert!(taps.contains_key("good"));
    }

    #[test]
    fn a_broken_config_refuses_writes() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("cli").join("byk.config.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{not json").unwrap();

        let error = set(&path, "hello", Path::new("/tmp/h.byk.json")).unwrap_err();
        assert!(error.contains("cannot be read as a JSON object"), "{error}");
        // 原文件一个字节都不该被动
        assert_eq!(fs::read_to_string(&path).unwrap(), "{not json");
    }
}
