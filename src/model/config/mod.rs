//! `byk.config.json` 的文档层：按点号地址读写，坏文件拒绝覆盖。
//!
//! 地址树与取值类型在 [`schema`]；这里只管在 JSON 上落键、剪掉空对象，以及在文件读不懂
//! 时不让写回把用户剩下的内容抹掉。

pub(crate) mod schema;

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::i18n::trf;
use schema::Target;

/// 一个设置项的当前值。
#[derive(Debug)]
pub(crate) struct Shown {
    /// 直接打印给人的形式。
    pub(crate) value: String,
    /// 规范化 JSON，`--json` 用。
    pub(crate) json: Value,
    /// 值来自默认值，而不是文件。
    pub(crate) is_default: bool,
    /// 文件里的值读不懂时的那行警告。
    pub(crate) warning: Option<String>,
}

/// `~/.fcbyk/alias/.cli/byk.config.json`。
pub(crate) struct Config {
    path: std::path::PathBuf,
    object: Map<String, Value>,
    warning: Option<String>,
    /// 文件存在却读不懂：读给默认值，写要拒绝。
    usable: bool,
}

impl Config {
    /// 缺文件是常态；读不懂时给出警告并标记不可写回。
    pub(crate) fn load(path: &Path) -> Self {
        let unusable = |warning: String| Self {
            path: path.to_path_buf(),
            object: Map::new(),
            warning: Some(warning),
            usable: false,
        };

        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Self {
                    path: path.to_path_buf(),
                    object: Map::new(),
                    warning: None,
                    usable: true,
                };
            }
            Err(e) => {
                return unusable(trf!(
                    "Warning: failed to read {}: {}; using defaults",
                    "警告：读取 {} 失败：{}；改用默认值",
                    path.display(),
                    e
                ));
            }
        };

        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(object)) => Self {
                path: path.to_path_buf(),
                object,
                warning: None,
                usable: true,
            },
            Ok(_) => unusable(trf!(
                "Warning: {} is not a JSON object; using defaults",
                "警告：{} 不是 JSON 对象；改用默认值",
                path.display()
            )),
            Err(e) => unusable(trf!(
                "Warning: failed to parse {}: {}; using defaults",
                "警告：解析 {} 失败：{}；改用默认值",
                path.display(),
                e
            )),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// 读取时的一行警告（文件读不懂、不是对象）。
    pub(crate) fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// 一个地址的当前值；组不是值，会报错并列出子项。
    pub(crate) fn shown(&self, target: &Target) -> Result<Shown, String> {
        match target {
            Target::Leaf { segments, leaf } => Ok(self.shown_leaf(target, segments, leaf)),
            Target::Group { children, .. } => {
                let names: Vec<String> = children
                    .iter()
                    .map(|(name, _)| format!("{}.{name}", target.path()))
                    .collect();
                Err(trf!(
                    "{} is a group, not a value\nAvailable: {}",
                    "{} 是分组，不是单个值\n可选：{}",
                    target.path(),
                    names.join(", ")
                ))
            }
        }
    }

    /// 校验并写入；返回规范化后的展示形式。
    pub(crate) fn set(&mut self, target: &Target, raw: &str) -> Result<String, String> {
        if !self.usable {
            return Err(self.cannot_write());
        }
        match target {
            Target::Leaf { segments, leaf } => {
                let value = leaf
                    .parse(raw)
                    .map_err(|expected| invalid_value(target, raw, &expected))?;
                self.insert(segments, value.clone())?;
                Ok(leaf.render(&value))
            }
            Target::Group { children, .. } => {
                let names: Vec<String> = children
                    .iter()
                    .map(|(name, _)| format!("{}.{name}", target.path()))
                    .collect();
                Err(trf!(
                    "{} is a group, not a value\nAvailable: {}",
                    "{} 是分组，不是单个值\n可选：{}",
                    target.path(),
                    names.join(", ")
                ))
            }
        }
    }

    /// 删掉一个键，回到默认值；返回可直接打印的一行结果。
    pub(crate) fn unset(&mut self, target: &Target) -> Result<String, String> {
        if !self.usable {
            return Err(self.cannot_write());
        }
        match target {
            Target::Leaf { segments, leaf } => {
                self.remove(segments);
                let default = leaf.default_value();
                Ok(trf!(
                    "{} = {} (default)",
                    "{} = {}（默认）",
                    target.path(),
                    leaf.render(&default)
                ))
            }
            Target::Group { children, .. } => {
                let names: Vec<String> = children
                    .iter()
                    .map(|(name, _)| format!("{}.{name}", target.path()))
                    .collect();
                Err(trf!(
                    "{} is a group, not a value\nAvailable: {}",
                    "{} 是分组，不是单个值\n可选：{}",
                    target.path(),
                    names.join(", ")
                ))
            }
        }
    }

    /// 读不懂的文件不能写回：拿空对象覆盖等于把用户剩下的键烧掉。
    pub(crate) fn check_writable(&self) -> Result<(), String> {
        if self.usable {
            Ok(())
        } else {
            Err(self.cannot_write())
        }
    }

    /// 文档本身；写盘由调用方负责（model 不碰文件 I/O 的工具层）。
    pub(crate) fn object(&self) -> &Map<String, Value> {
        &self.object
    }

    /// config 里的 `lock` 字段原值；存在即锁开启。
    pub(crate) fn lock_value(&self) -> Option<&Value> {
        self.object.get("lock")
    }

    pub(crate) fn lock_enabled(&self) -> bool {
        self.object.contains_key("lock")
    }

    pub(crate) fn set_lock_hash(&mut self, hash: &str) {
        self.object
            .insert("lock".to_string(), Value::String(hash.to_string()));
    }

    pub(crate) fn clear_lock(&mut self) -> bool {
        self.object.remove("lock").is_some()
    }

    /// 文件里所有读不懂的值，各配一行警告。
    pub(crate) fn value_warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        for (_, target) in schema::leaves() {
            if let Ok(shown) = self.shown(&target)
                && let Some(warning) = shown.warning
            {
                warnings.push(warning);
            }
        }
        warnings
    }

    fn shown_leaf(
        &self,
        target: &Target,
        segments: &[String],
        leaf: &'static schema::Leaf,
    ) -> Shown {
        let default = leaf.default_value();
        let Some(stored) = lookup(&self.object, segments) else {
            return Shown {
                value: leaf.render(&default),
                json: default,
                is_default: true,
                warning: None,
            };
        };

        match leaf.read(stored) {
            Ok(value) => Shown {
                value: leaf.render(&value),
                json: value,
                is_default: false,
                warning: None,
            },
            Err(_) => Shown {
                value: leaf.render(&default),
                json: default.clone(),
                is_default: true,
                warning: Some(trf!(
                    "Warning: invalid value for {}: {}; using default ({})",
                    "警告：{} 的值无效：{}；改用默认值（{}）",
                    target.path(),
                    stored,
                    leaf.render(&default)
                )),
            },
        }
    }

    /// 一次只改一个键，其余字段原样留着。
    fn insert(&mut self, segments: &[String], value: Value) -> Result<(), String> {
        let mut current = &mut self.object;
        for (index, segment) in segments.iter().enumerate() {
            if index + 1 == segments.len() {
                current.insert(segment.clone(), value);
                return Ok(());
            }

            let entry = current
                .entry(segment.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            current = entry.as_object_mut().ok_or_else(|| {
                trf!(
                    "{:?} must be a JSON object in the settings file; fix it first",
                    "{:?} 在设置文件里必须是 JSON 对象；请先修好它",
                    segments[..=index].join(".")
                )
            })?;
        }
        Ok(())
    }

    /// 删除一个键，并自底向上剪掉空对象。
    fn remove(&mut self, segments: &[String]) -> bool {
        remove_in(&mut self.object, segments)
    }

    pub(crate) fn text(&self, path: &str) -> Option<String> {
        let leaf = schema::static_leaf(path)?;
        let segments: Vec<String> = path.split('.').map(str::to_string).collect();
        let stored = lookup(&self.object, &segments)?;
        leaf.read(stored).ok().map(|value| leaf.render(&value))
    }

    fn cannot_write(&self) -> String {
        trf!(
            "{} cannot be read as a JSON object\nHint: fix or delete it before changing settings",
            "{} 无法按 JSON 对象读取\n提示：修改设置前先修好或删除它",
            self.path.display()
        )
    }
}

fn lookup<'a>(object: &'a Map<String, Value>, segments: &[String]) -> Option<&'a Value> {
    let (first, rest) = segments.split_first()?;
    let mut current = object.get(first)?;
    for segment in rest {
        current = current.as_object()?.get(segment)?;
    }
    Some(current)
}

fn remove_in(object: &mut Map<String, Value>, segments: &[String]) -> bool {
    let (first, rest) = match segments.split_first() {
        Some(parts) => parts,
        None => return false,
    };
    if rest.is_empty() {
        return object.remove(first).is_some();
    }

    let empty = {
        let Some(child) = object.get_mut(first).and_then(Value::as_object_mut) else {
            return false;
        };
        if !remove_in(child, rest) {
            return false;
        }
        child.is_empty()
    };
    if empty {
        object.remove(first);
    }
    true
}

fn invalid_value(target: &Target, raw: &str, expected: &str) -> String {
    trf!(
        "Invalid value for {}: {:?}\n{}",
        "{} 的值无效：{:?}\n{}",
        target.path(),
        raw,
        expected
    )
}

#[cfg(test)]
mod tests {
    use super::super::PathLayout;
    use super::schema::resolve;
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn layout(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        fs::create_dir_all(root.join("alias")).unwrap();
        fs::create_dir_all(root.join("alias").join(".cli")).unwrap();
        (temp, root)
    }

    fn set(root: &Path, path: &str, value: &str) -> Result<String, String> {
        let layout = layout(root);
        let target = resolve(path)?;
        let mut config = Config::load(&layout.config_path());
        let rendered = config.set(&target, value)?;
        persist(&config, root);
        Ok(rendered)
    }

    fn unset(root: &Path, path: &str) -> Result<String, String> {
        let layout = layout(root);
        let target = resolve(path)?;
        let mut config = Config::load(&layout.config_path());
        let note = config.unset(&target)?;
        persist(&config, root);
        Ok(note)
    }

    fn config_file(root: &Path) -> PathBuf {
        root.join("alias").join(".cli").join("byk.config.json")
    }

    fn persist(config: &Config, root: &Path) {
        let mut text = serde_json::to_string_pretty(config.object()).unwrap();
        text.push('\n');
        fs::write(config_file(root), text).unwrap();
    }

    fn read(root: &Path) -> Value {
        let text = fs::read_to_string(config_file(root)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    #[test]
    fn set_writes_nested_json_and_get_reads_it_back() {
        let (_temp, root) = fixture();

        assert_eq!(set(&root, "net.github", "ghproxy").unwrap(), "ghproxy");
        assert_eq!(read(&root), json!({"net": {"github": "ghproxy"}}));

        let layout = layout(&root);
        let config = Config::load(&layout.config_path());
        let target = resolve("net.github").unwrap();
        let shown = config.shown(&target).unwrap();
        assert_eq!(shown.value, "ghproxy");
        assert!(!shown.is_default);
    }

    #[test]
    fn missing_values_fall_back_to_the_default() {
        let (_temp, root) = fixture();
        let layout = layout(&root);
        let config = Config::load(&layout.config_path());

        let target = resolve("net.github").unwrap();
        let shown = config.shown(&target).unwrap();
        assert_eq!(shown.value, "direct");
        assert!(shown.is_default);
    }

    #[test]
    fn unset_prunes_the_empty_group() {
        let (_temp, root) = fixture();

        set(&root, "net.github", "ghproxy").unwrap();
        assert_eq!(
            unset(&root, "net.github").unwrap(),
            "net.github = direct (default)"
        );
        assert_eq!(read(&root), json!({}));
    }

    #[test]
    fn invalid_values_never_reach_the_file() {
        let (_temp, root) = fixture();

        let error = set(&root, "net.github", "mirror").unwrap_err();
        assert_eq!(
            error,
            "Invalid value for net.github: \"mirror\"\nExpected: direct, ghproxy"
        );
        assert!(!config_file(&root).exists());
    }

    #[test]
    fn a_broken_file_is_readable_but_not_writable() {
        let (_temp, root) = fixture();
        fs::write(config_file(&root), "{not json").unwrap();

        let error = set(&root, "net.github", "ghproxy").unwrap_err();
        assert!(error.contains("cannot be read as a JSON object"), "{error}");

        // 原文件一个字节都不该被动
        assert_eq!(fs::read_to_string(config_file(&root)).unwrap(), "{not json");
    }

    #[test]
    fn unknown_keys_survive_every_write() {
        let (_temp, root) = fixture();
        fs::write(
            config_file(&root),
            json!({
                "future": {"key": 1},
                "net": {"github": "direct", "note": "keep me"},
                "domains": {"proj": {"path": "/tmp"}}
            })
            .to_string(),
        )
        .unwrap();

        set(&root, "net.github", "ghproxy").unwrap();

        let after = read(&root);
        assert_eq!(after["future"]["key"], json!(1));
        assert_eq!(after["net"]["note"], json!("keep me"));
        assert_eq!(after["domains"]["proj"]["path"], json!("/tmp"));
    }

    #[test]
    fn a_group_cannot_be_read_or_written() {
        let (_temp, root) = fixture();
        let layout = layout(&root);
        let config = Config::load(&layout.config_path());

        let target = resolve("net").unwrap();
        let error = config.shown(&target).unwrap_err();
        assert!(error.contains("net is a group"), "{error}");
        assert!(error.contains("net.github"), "{error}");
    }
}
