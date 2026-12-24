//! `byk.config.json` 的文档层：读写 `lang` 与 `taps` 共用的 JSON 对象。
//!
//! 文件读不懂时给默认值并拒绝写回：拿空对象覆盖会把用户剩下的键抹掉。

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::i18n::trf;

/// `lang` 的可选取值，顺序即报错与补全的展示顺序。
pub(crate) const LANG_VALUES: &[&str] = &["auto", "en", "zh"];
pub(crate) const DEFAULT_LANG: &str = "auto";

/// `lang` 的生效值；文件里的值读不懂时附带一行警告。
pub(crate) struct ShownLang {
    pub(crate) value: &'static str,
    pub(crate) warning: Option<String>,
}

/// `~/.byk/cli/byk.config.json`。
pub(crate) struct Config {
    path: PathBuf,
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

    /// 读取时的一行警告（文件读不懂、不是对象）。
    pub(crate) fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// 文件里合法的 `lang` 原始值；缺键或值不合法返回 `None`（走 `auto` 的 locale）。
    pub(crate) fn stored_lang(&self) -> Option<&'static str> {
        parse_lang(self.object.get("lang")?.as_str()?)
    }

    /// `lang` 的生效值：缺键或非法值回落到默认 `auto`。
    pub(crate) fn shown_lang(&self) -> ShownLang {
        match self.stored_lang() {
            Some(value) => ShownLang {
                value,
                warning: None,
            },
            None => match self.object.get("lang") {
                None => ShownLang {
                    value: DEFAULT_LANG,
                    warning: None,
                },
                Some(stored) => ShownLang {
                    value: DEFAULT_LANG,
                    warning: Some(trf!(
                        "Warning: invalid value for lang: {}; using default ({})",
                        "警告：lang 的值无效：{}；改用默认值（{}）",
                        stored,
                        DEFAULT_LANG
                    )),
                },
            },
        }
    }

    /// 校验并写入 `lang`；坏文件拒绝改动。
    pub(crate) fn set_lang(&mut self, raw: &str) -> Result<(), String> {
        if !self.usable {
            return Err(self.cannot_write());
        }
        let value = parse_lang(raw).ok_or_else(|| {
            trf!(
                "Invalid value for lang: {:?}\nExpected: {}",
                "lang 的值无效：{:?}\n应为：{}",
                raw,
                LANG_VALUES.join(", ")
            )
        })?;
        self.object
            .insert("lang".to_string(), Value::String(value.to_string()));
        Ok(())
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

    /// 文档的可变引用；写盘由调用方负责。tap 注册表等动态键走这里。
    pub(crate) fn object_mut(&mut self) -> &mut Map<String, Value> {
        &mut self.object
    }

    fn cannot_write(&self) -> String {
        trf!(
            "{} cannot be read as a JSON object\nHint: fix or delete it before changing settings",
            "{} 无法按 JSON 对象读取\n提示：修改设置前先修好或删除它",
            self.path.display()
        )
    }
}

fn parse_lang(value: &str) -> Option<&'static str> {
    LANG_VALUES.iter().copied().find(|choice| *choice == value)
}

#[cfg(test)]
mod tests {
    use super::super::PathLayout;
    use super::*;
    use serde_json::json;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        fs::create_dir_all(root.join("alias")).unwrap();
        fs::create_dir_all(root.join("cli")).unwrap();
        (temp, root)
    }

    fn config_file(root: &Path) -> PathBuf {
        root.join("cli").join("byk.config.json")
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
    fn set_lang_writes_a_value_and_reads_it_back() {
        let (_temp, root) = fixture();
        let path = config_file(&root);

        let mut config = Config::load(&path);
        config.set_lang("en").unwrap();
        persist(&config, &root);
        assert_eq!(read(&root), json!({"lang": "en"}));

        let loaded = Config::load(&path);
        assert_eq!(loaded.stored_lang(), Some("en"));
        assert_eq!(loaded.shown_lang().value, "en");
        assert!(loaded.shown_lang().warning.is_none());
    }

    #[test]
    fn missing_lang_falls_back_to_auto() {
        let (_temp, root) = fixture();
        let config = Config::load(&config_file(&root));

        assert_eq!(config.stored_lang(), None);
        let shown = config.shown_lang();
        assert_eq!(shown.value, "auto");
        assert!(shown.warning.is_none());
    }

    #[test]
    fn invalid_lang_reads_as_auto_with_a_warning() {
        let (_temp, root) = fixture();
        fs::write(config_file(&root), r#"{"lang": "fr"}"#).unwrap();

        let config = Config::load(&config_file(&root));
        assert_eq!(config.stored_lang(), None);
        let shown = config.shown_lang();
        assert_eq!(shown.value, "auto");
        assert!(shown.warning.unwrap().contains("invalid value for lang"));
    }

    #[test]
    fn invalid_values_never_reach_the_file() {
        let (_temp, root) = fixture();
        let mut config = Config::load(&config_file(&root));

        let error = config.set_lang("fr").unwrap_err();
        assert_eq!(
            error,
            "Invalid value for lang: \"fr\"\nExpected: auto, en, zh"
        );
        assert!(!config_file(&root).exists());
    }

    #[test]
    fn a_broken_file_is_readable_but_not_writable() {
        let (_temp, root) = fixture();
        fs::write(config_file(&root), "{not json").unwrap();

        let mut config = Config::load(&config_file(&root));
        assert!(config.warning().is_some());
        assert_eq!(config.shown_lang().value, "auto");
        let error = config.set_lang("en").unwrap_err();
        assert!(error.contains("cannot be read as a JSON object"), "{error}");
        assert_eq!(fs::read_to_string(config_file(&root)).unwrap(), "{not json");
    }

    #[test]
    fn unknown_keys_survive_a_lang_write() {
        let (_temp, root) = fixture();
        fs::write(
            config_file(&root),
            json!({
                "future": {"key": 1},
                "domains": {"proj": {"path": "/tmp"}}
            })
            .to_string(),
        )
        .unwrap();

        let layout = PathLayout::from_dirs(root.clone(), root.join("alias"));
        let mut config = Config::load(&layout.config_path());
        config.set_lang("zh").unwrap();
        persist(&config, &root);

        let after = read(&root);
        assert_eq!(after["lang"], json!("zh"));
        assert_eq!(after["future"]["key"], json!(1));
        assert_eq!(after["domains"]["proj"]["path"], json!("/tmp"));
    }
}
