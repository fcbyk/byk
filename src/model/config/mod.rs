//! `byk.config.json` 的文档层：按点号地址读写，坏文件拒绝覆盖。
//!
//! 地址树与取值类型在 [`schema`]；这里只管在 JSON 上落键、剪掉空对象，以及在文件读不懂
//! 时不让写回把用户剩下的内容抹掉。

pub(crate) mod schema;

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use super::domain::{DEFAULT_DOMAIN, DOMAINS_KEY, Domains};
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

/// `~/.byk/cli/byk.config.json`。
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

    pub(crate) fn raw(&self) -> &Map<String, Value> {
        &self.object
    }

    /// 一个地址的当前值；组不是值，会报错并列出子项。
    pub(crate) fn shown(&self, target: &Target, domains: &Domains) -> Result<Shown, String> {
        match target {
            Target::Leaf { segments, leaf } => Ok(self.shown_leaf(target, segments, leaf)),
            Target::Field { name, field, .. } => self.shown_field(name, field, domains),
            Target::Entry { name, .. } => {
                let Some(domain) = domains.get(name) else {
                    return Err(unknown_domain(name));
                };
                let value = entry_json(domain);
                Ok(Shown {
                    value: value.to_string(),
                    json: value,
                    is_default: self.entry(name).is_none(),
                    warning: None,
                })
            }
            Target::Map { .. } => {
                let mut object = Map::new();
                for domain in domains.iter() {
                    object.insert(domain.name.clone(), entry_json(domain));
                }
                let value = Value::Object(object);
                Ok(Shown {
                    value: value.to_string(),
                    json: value,
                    is_default: false,
                    warning: None,
                })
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

    /// 校验并写入；返回规范化后的展示形式。
    pub(crate) fn set(
        &mut self,
        target: &Target,
        raw: &str,
        domains: &Domains,
    ) -> Result<String, String> {
        if !self.usable {
            return Err(self.cannot_write());
        }
        match target {
            Target::Leaf { segments, leaf } => {
                let value = leaf
                    .kind
                    .parse(raw)
                    .map_err(|expected| invalid_value(target, raw, &expected))?;
                self.insert(segments, value.clone())?;
                Ok(leaf.kind.render(&value))
            }
            Target::Field {
                segments,
                name,
                field,
            } => {
                let value = field
                    .kind
                    .parse(raw)
                    .map_err(|expected| invalid_value(target, raw, &expected))?;
                if field.name == "path" {
                    let path = value.as_str().unwrap_or_default();
                    if !Path::new(path).is_dir() {
                        return Err(trf!(
                            "Not a directory: {}\nHint: the root must already exist",
                            "不是目录：{}\n提示：根目录必须已经存在",
                            path
                        ));
                    }
                }
                if field.name == "merge" && name == DEFAULT_DOMAIN && value == Value::Bool(false) {
                    return Err(trf!(
                        "The default domain {:?} always joins bare lookups\nHint: only `path` applies to it",
                        "默认域 {:?} 总是参与裸调用\n提示：它只认 `path` 字段",
                        name
                    ));
                }
                self.insert(segments, value.clone())?;
                self.materialize_path(name, domains);
                self.tidy(name);
                Ok(field.kind.render(&value))
            }
            Target::Entry { .. } => Err(trf!(
                "{} is a domain, not a value\nHint: address one of its fields, e.g. {}.path",
                "{} 是域，不是单个值\n提示：请指定它的字段，例如 {}.path",
                target.path(),
                target.path()
            )),
            Target::Map { .. } => Err(trf!(
                "{} is a collection, not a value\nHint: address one domain, e.g. {}.proj.path",
                "{} 是域集合，不是单个值\n提示：请指定其中一个域，例如 {}.proj.path",
                target.path(),
                target.path()
            )),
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
                let default = leaf.kind.default_value(leaf.default);
                Ok(trf!(
                    "{} = {} (default)",
                    "{} = {}（默认）",
                    target.path(),
                    leaf.kind.render(&default)
                ))
            }
            Target::Field {
                segments,
                name,
                field,
            } => {
                if field.name == "path" {
                    return Err(trf!(
                        "domains.{0}.path is required\nHint: `unset domains.{0}` resets the whole domain",
                        "domains.{0}.path 是必需字段\n提示：用 `unset domains.{0}` 注销整个域",
                        name
                    ));
                }
                if field.name == "merge" && name == DEFAULT_DOMAIN {
                    return Err(trf!(
                        "The default domain {:?} always joins bare lookups\nHint: only `path` applies to it",
                        "默认域 {:?} 总是参与裸调用\n提示：它只认 `path` 字段",
                        name
                    ));
                }
                self.remove(segments);
                self.tidy(name);
                let default = if field.name == "merge" { "false" } else { "0" };
                let default = field.kind.default_value(default);
                Ok(trf!(
                    "{} = {} (default)",
                    "{} = {}（默认）",
                    target.path(),
                    field.kind.render(&default)
                ))
            }
            Target::Entry { segments, .. } => {
                if self.remove(segments) {
                    Ok(trf!("Removed {}", "已移除 {}", target.path()))
                } else {
                    Ok(trf!("{} was not configured", "{} 未配置", target.path()))
                }
            }
            Target::Map { .. } => Err(trf!(
                "{} is a collection\nHint: `unset domains.<name>` removes one domain",
                "{} 是域集合\n提示：用 `unset domains.<name>` 移除其中一个域",
                target.path()
            )),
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

    /// 设置里的 `domains` 子树；缺省为空对象，读不懂的整份设置报错。
    pub(crate) fn domains_subtree(&self) -> Result<Value, String> {
        if !self.usable {
            return Err(trf!(
                "{} cannot be read as a JSON object",
                "{} 无法按 JSON 对象读取",
                self.path.display()
            ));
        }
        Ok(self
            .object
            .get(super::domain::DOMAINS_KEY)
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new())))
    }

    /// 文件里所有读不懂的值，各配一行警告。
    pub(crate) fn value_warnings(&self, domains: &Domains) -> Vec<String> {
        let mut warnings = Vec::new();
        for (_, target) in schema::leaves() {
            if let Ok(shown) = self.shown(&target, domains)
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
        let default = leaf.kind.default_value(leaf.default);
        let Some(stored) = lookup(&self.object, segments) else {
            return Shown {
                value: leaf.kind.render(&default),
                json: default,
                is_default: true,
                warning: None,
            };
        };

        match leaf.kind.read(stored) {
            Ok(value) => Shown {
                value: leaf.kind.render(&value),
                json: value,
                is_default: false,
                warning: None,
            },
            Err(_) => Shown {
                value: leaf.kind.render(&default),
                json: default.clone(),
                is_default: true,
                warning: Some(trf!(
                    "Warning: invalid value for {}: {}; using default ({})",
                    "警告：{} 的值无效：{}；改用默认值（{}）",
                    target.path(),
                    stored,
                    leaf.kind.render(&default)
                )),
            },
        }
    }

    fn shown_field(
        &self,
        name: &str,
        field: &'static schema::Field,
        domains: &Domains,
    ) -> Result<Shown, String> {
        let Some(domain) = domains.get(name) else {
            return Err(unknown_domain(name));
        };
        // 字符串简写等同于只写了 `path`
        let present = match self.entry(name) {
            Some(Value::String(_)) => field.name == "path",
            Some(Value::Object(map)) => map.contains_key(field.name),
            _ => false,
        };

        let (value, json) = match field.name {
            "path" => (
                domain.root.display().to_string(),
                Value::String(domain.root.to_string_lossy().into_owned()),
            ),
            "merge" => (
                if domain.merge { "true" } else { "false" }.to_string(),
                Value::Bool(domain.merge),
            ),
            _ => unreachable!("domain fields are path and merge"),
        };

        Ok(Shown {
            value,
            json,
            is_default: !present,
            warning: None,
        })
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

            // `"proj": "/path"` 的简写：只给了根，先补成对象再往下写
            if let Value::String(path) = entry
                && index == 1
                && segments[0] == DOMAINS_KEY
            {
                let mut fields = Map::new();
                fields.insert("path".to_string(), Value::String(std::mem::take(path)));
                *entry = Value::Object(fields);
            }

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

    /// alias 的根有默认值：只写别的字段时，把生效的根补进去，条目才是完整的。
    fn materialize_path(&mut self, name: &str, domains: &Domains) {
        let Some(domain) = domains.get(name) else {
            return;
        };
        let Some(entry) = self
            .object
            .get_mut(DOMAINS_KEY)
            .and_then(Value::as_object_mut)
            .and_then(|domains| domains.get_mut(name))
            .and_then(Value::as_object_mut)
        else {
            return;
        };
        entry
            .entry("path".to_string())
            .or_insert_with(|| Value::String(domain.root.to_string_lossy().into_owned()));
    }

    /// 写完之后收敛成规范形式：alias 永远带 `merge: true`，其余不写 `merge: false`。
    fn tidy(&mut self, name: &str) {
        let Some(entry) = self
            .object
            .get_mut(DOMAINS_KEY)
            .and_then(Value::as_object_mut)
            .and_then(|domains| domains.get_mut(name))
            .and_then(Value::as_object_mut)
        else {
            return;
        };

        if name == DEFAULT_DOMAIN {
            entry.insert("merge".to_string(), Value::Bool(true));
        } else if matches!(entry.get("merge"), Some(Value::Bool(false))) {
            entry.remove("merge");
        }
    }

    fn entry(&self, name: &str) -> Option<&Value> {
        self.object.get(DOMAINS_KEY)?.as_object()?.get(name)
    }

    pub(crate) fn text(&self, path: &str) -> Option<String> {
        let leaf = schema::static_leaf(path)?;
        let segments: Vec<String> = path.split('.').map(str::to_string).collect();
        let stored = lookup(&self.object, &segments)?;
        leaf.kind
            .read(stored)
            .ok()
            .map(|value| leaf.kind.render(&value))
    }

    /// 静态叶子的有效值：缺键、手写的值读不懂，都给默认值。
    fn cannot_write(&self) -> String {
        trf!(
            "{} cannot be read as a JSON object\nHint: fix or delete it before changing settings",
            "{} 无法按 JSON 对象读取\n提示：修改设置前先修好或删除它",
            self.path.display()
        )
    }
}

fn entry_json(domain: &super::Domain) -> Value {
    let mut object = Map::new();
    object.insert(
        "path".to_string(),
        Value::String(domain.root.to_string_lossy().into_owned()),
    );
    object.insert("merge".to_string(), Value::Bool(domain.merge));
    Value::Object(object)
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

fn unknown_domain(name: &str) -> String {
    trf!(
        "Unknown domain: {:?}\nHint: `byk -c config list` shows what is registered",
        "未知域：{:?}\n提示：用 `byk -c config list` 查看已登记的域",
        name
    )
}

#[cfg(test)]
mod tests {
    use super::super::PathLayout;
    use super::schema::{Intent, resolve};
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
        fs::create_dir_all(root.join("cli")).unwrap();
        (temp, root)
    }

    fn set(root: &Path, path: &str, value: &str) -> Result<String, String> {
        let layout = layout(root);
        // 已登记的域直接改；没登记的先按 `--new` 建
        let target = resolve(path, layout.domains(), Intent::Write { create: false })
            .or_else(|_| resolve(path, layout.domains(), Intent::Write { create: true }))?;
        let mut config = Config::load(&layout.config_path());
        let rendered = config.set(&target, value, layout.domains())?;
        persist(&config, root);
        Ok(rendered)
    }

    fn unset(root: &Path, path: &str) -> Result<String, String> {
        let layout = layout(root);
        let target = resolve(path, layout.domains(), Intent::Read)?;
        let mut config = Config::load(&layout.config_path());
        let note = config.unset(&target)?;
        persist(&config, root);
        Ok(note)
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
    fn set_writes_nested_json_and_get_reads_it_back() {
        let (_temp, root) = fixture();

        assert_eq!(set(&root, "net.github", "ghproxy").unwrap(), "ghproxy");
        assert_eq!(read(&root), json!({"net": {"github": "ghproxy"}}));

        let layout = layout(&root);
        let config = Config::load(&layout.config_path());
        let target = resolve("net.github", layout.domains(), Intent::Read).unwrap();
        let shown = config.shown(&target, layout.domains()).unwrap();
        assert_eq!(shown.value, "ghproxy");
        assert!(!shown.is_default);
    }

    #[test]
    fn missing_values_fall_back_to_the_default() {
        let (_temp, root) = fixture();
        let layout = layout(&root);
        let config = Config::load(&layout.config_path());

        let target = resolve("net.github", layout.domains(), Intent::Read).unwrap();
        let shown = config.shown(&target, layout.domains()).unwrap();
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
    fn a_new_domain_is_created_by_its_path() {
        let (_temp, root) = fixture();
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();

        set(&root, "domains.proj.path", proj.to_str().unwrap()).unwrap();

        assert_eq!(
            read(&root)["domains"]["proj"],
            json!({"path": proj.to_string_lossy()})
        );

        // 不参与合并、优先级 0 都不写进文件
        assert!(read(&root)["domains"]["proj"].get("merge").is_none());
    }

    #[test]
    fn unsetting_a_domain_removes_it_and_the_empty_map() {
        let (_temp, root) = fixture();
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        set(&root, "domains.proj.path", proj.to_str().unwrap()).unwrap();

        assert_eq!(
            unset(&root, "domains.proj").unwrap(),
            "Removed domains.proj"
        );
        assert_eq!(read(&root), json!({}));
        assert_eq!(
            unset(&root, "domains.proj").unwrap_err(),
            "Unknown domain: \"proj\"\nHint: `byk -c config list` shows what is registered"
        );
    }

    #[test]
    fn the_default_domain_writes_merge_true_and_can_be_reset() {
        let (_temp, root) = fixture();

        set(&root, "domains.alias.merge", "true").unwrap();
        let entry = read(&root)["domains"]["alias"].clone();
        assert_eq!(entry["merge"], json!(true));
        assert_eq!(entry["path"], json!(root.join("alias").to_string_lossy()));

        // 回默认：删掉整条，注册表重建后回到内置根
        unset(&root, "domains.alias").unwrap();
        assert!(read(&root).get("domains").is_none());
        let layout = layout(&root);
        let alias = layout.domains().get("alias").unwrap();
        assert_eq!(alias.root, root.join("alias"));
        assert!(alias.merge);
    }

    #[test]
    fn unsetting_merge_drops_the_field() {
        let (_temp, root) = fixture();
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        set(&root, "domains.proj.path", proj.to_str().unwrap()).unwrap();
        set(&root, "domains.proj.merge", "true").unwrap();

        unset(&root, "domains.proj.merge").unwrap();

        assert_eq!(
            read(&root)["domains"]["proj"],
            json!({"path": proj.to_string_lossy()})
        );
    }

    #[test]
    fn the_path_of_a_domain_cannot_be_unset() {
        let (_temp, root) = fixture();
        let error = unset(&root, "domains.alias.path").unwrap_err();
        assert!(error.contains("path is required"), "{error}");
    }

    #[test]
    fn the_default_domain_cannot_leave_bare_lookups() {
        let (_temp, root) = fixture();
        let error = set(&root, "domains.alias.merge", "false").unwrap_err();
        assert!(error.contains("always joins bare lookups"), "{error}");
    }

    #[test]
    fn a_string_shorthand_becomes_an_object_when_a_field_is_written() {
        let (_temp, root) = fixture();
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        fs::write(
            config_file(&root),
            json!({"domains": {"proj": proj.to_string_lossy()}}).to_string(),
        )
        .unwrap();

        set(&root, "domains.proj.merge", "true").unwrap();

        assert_eq!(
            read(&root)["domains"]["proj"],
            json!({"path": proj.to_string_lossy(), "merge": true})
        );
    }

    #[test]
    fn unknown_keys_survive_every_write() {
        let (_temp, root) = fixture();
        fs::write(
            config_file(&root),
            json!({
                "future": {"key": 1},
                "net": {"github": "direct", "note": "keep me"},
                "domains": {"proj": {"path": "/tmp", "extra": true}}
            })
            .to_string(),
        )
        .unwrap();

        set(&root, "net.github", "ghproxy").unwrap();
        set(&root, "domains.proj.merge", "true").unwrap();

        let after = read(&root);
        assert_eq!(after["future"]["key"], json!(1));
        assert_eq!(after["net"]["note"], json!("keep me"));
        assert_eq!(after["domains"]["proj"]["extra"], json!(true));
    }

    #[test]
    fn a_group_cannot_be_read_or_written() {
        let (_temp, root) = fixture();
        let layout = layout(&root);
        let config = Config::load(&layout.config_path());

        let target = resolve("net", layout.domains(), Intent::Read).unwrap();
        let error = config.shown(&target, layout.domains()).unwrap_err();
        assert!(error.contains("net is a group"), "{error}");
        assert!(error.contains("net.github"), "{error}");
    }

    #[test]
    fn domains_render_as_json_for_scripting() {
        let (_temp, root) = fixture();
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        set(&root, "domains.proj.path", proj.to_str().unwrap()).unwrap();

        let layout = layout(&root);
        let config = Config::load(&layout.config_path());
        let target = resolve("domains", layout.domains(), Intent::Read).unwrap();
        let shown = config.shown(&target, layout.domains()).unwrap();
        let value: Value = serde_json::from_str(&shown.value).unwrap();

        assert_eq!(value["proj"]["path"], json!(proj.to_string_lossy()));
        assert_eq!(value["proj"]["merge"], json!(false));
        assert_eq!(value["alias"]["merge"], json!(true));
    }
}
