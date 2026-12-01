//! 文件域：名字到根目录的注册表。
//!
//! `work` 与 `special` 不是目录域，不进表——前者根随调用目录变，后者根本不对应文件目录。
//! 其余（现在只有默认域）都是表里的一条，加域只需往表里插一条。
//!
//! 域名解析对所有域一视同仁：全名永远命中自己，否则按最小唯一前缀。加域时只禁止
//! 与内置域名相同——同一字面量许两个主人会永远歧义；互为前缀是合法的。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::scope::Scope;

/// 默认域的名字：CLI 别名目录。改这个名字只影响用户可见写法——代码里没有第二处硬编码。
pub(crate) const DEFAULT_DOMAIN: &str = "alias";

/// `byk.config.json` 里登记额外域的键。
pub(crate) const DOMAINS_KEY: &str = "domains";

/// 一行的域说明：帮助的 `Domains:` 段与首词补全共用，避免两处文案漂移。
///
/// `work` / `special` 是结构性内置域，`is_default` 只对命名域有意义。
pub(crate) fn domain_description(name: &str, is_default: bool) -> &'static str {
    match name {
        "work" => "Alias files in the current directory",
        "special" => "Special files: config, tap, shell",
        _ if is_default => "Alias files under the CLI home",
        _ => "Configured file domain",
    }
}

/// 名字是否合法：小写字母开头，后接小写字母、数字、`-`、`_`。
///
/// 必须是字母开头——`unknown_prefix` 只把全 ASCII 字母的头当域名形态，
/// 数字开头会被报成「未知别名」，指错方向。
pub(crate) fn validate_domain_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// 配置里的一条域声明。
pub(crate) struct DomainSpec {
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    /// 是否参与裸调用的合并空间。缺省为假——加域是显式的，进合并空间也得显式。
    pub(crate) merge: bool,
    /// 文件自己没写 `$priority` 时用的默认值。
    pub(crate) priority: i32,
}

/// 读 `byk.config.json` 的 `domains`：`{"proj": "/path"}` 或
/// `{"proj": {"path": ..., "merge": true, "priority": 5}}`。
///
/// 字符串是「只给根」的简写：不参与合并、优先级 0。对象里 `path` 必填，
/// `merge` 缺省为假、`priority` 缺省为 0。
///
/// `alias` 也允许出现在这里——它覆盖默认域的根与优先级。默认域永远参与合并，
/// 写 `merge: false` 只会得到一条警告。
///
/// 坏条目跳过并给出警告；目录不存在的仍然登记——否则 `proj@x` 会被报成「未知作用域」，
/// 而真实原因是那个目录没了。
pub(crate) fn parse_domains(value: Option<&serde_json::Value>) -> (Vec<DomainSpec>, Vec<String>) {
    let mut specs = Vec::new();
    let mut warnings = Vec::new();

    let Some(value) = value else {
        return (specs, warnings);
    };
    let Some(object) = value.as_object() else {
        warnings.push(format!(
            "Warning: {} must be a JSON object; ignored",
            DOMAINS_KEY
        ));
        return (specs, warnings);
    };

    for (name, raw) in object {
        if !validate_domain_name(name) {
            warnings.push(format!(
                "Warning: invalid domain name {:?}; use a lowercase letter then letters, digits, `-` or `_`",
                name
            ));
            continue;
        }
        if name == "work" || name == "special" {
            warnings.push(format!(
                "Warning: domain {:?} collides with a built-in domain; ignored",
                name
            ));
            continue;
        }

        let (path, merge, priority) = match raw {
            serde_json::Value::String(path) => (path.as_str(), false, 0),
            serde_json::Value::Object(fields) => {
                let Some(serde_json::Value::String(path)) = fields.get("path") else {
                    warnings.push(format!(
                        "Warning: domain {:?} needs a string `path`; ignored",
                        name
                    ));
                    continue;
                };
                let mut merge = false;
                match fields.get("merge") {
                    None => {}
                    Some(serde_json::Value::Bool(value)) => merge = *value,
                    Some(_) => {
                        warnings.push(format!(
                            "Warning: domain {:?} has a non-boolean `merge`; using false",
                            name
                        ));
                    }
                }
                if name == DEFAULT_DOMAIN && !merge && fields.contains_key("merge") {
                    warnings.push(format!(
                        "Warning: the default domain {:?} always joins bare lookups; `merge` ignored",
                        name
                    ));
                }
                let mut priority = 0;
                match fields.get("priority") {
                    None => {}
                    Some(serde_json::Value::Number(number)) => {
                        match number.as_i64().and_then(|value| i32::try_from(value).ok()) {
                            Some(value) => priority = value,
                            None => warnings.push(format!(
                                "Warning: domain {:?} has a `priority` outside a 32-bit integer; using 0",
                                name
                            )),
                        }
                    }
                    Some(_) => warnings.push(format!(
                        "Warning: domain {:?} has a non-number `priority`; using 0",
                        name
                    )),
                }
                (path.as_str(), merge, priority)
            }
            _ => {
                warnings.push(format!(
                    "Warning: domain {:?} must be a path string or an object; ignored",
                    name
                ));
                continue;
            }
        };

        let root = PathBuf::from(path);
        if !root.is_absolute() {
            warnings.push(format!(
                "Warning: domain {:?} needs an absolute path, got {:?}; ignored",
                name, path
            ));
            continue;
        }
        if !root.is_dir() {
            warnings.push(format!(
                "Warning: domain {:?} points at a missing directory: {}",
                name,
                root.display()
            ));
        }

        specs.push(DomainSpec {
            name: name.to_string(),
            root,
            // 默认域要是退出了合并，裸调用就少一半来源
            merge: merge || name == DEFAULT_DOMAIN,
            priority,
        });
    }

    (specs, warnings)
}

pub(crate) struct Domain {
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    /// 文件没写 `$priority` 时用的默认值。
    pub(crate) priority: i32,
    /// 是否参与裸调用的合并空间。
    pub(crate) merge: bool,
}

/// 命名域注册表；`work` / `special` 不在其中。
pub(crate) struct Domains {
    by_name: BTreeMap<String, Domain>,
    default: String,
}

impl Domains {
    /// 只带默认域的注册表；默认域参与合并、优先级 0。
    pub(crate) fn with_default(name: &str, root: PathBuf) -> Self {
        let mut by_name = BTreeMap::new();
        by_name.insert(
            name.to_string(),
            Domain {
                name: name.to_string(),
                root,
                priority: 0,
                merge: true,
            },
        );
        Self {
            by_name,
            default: name.to_string(),
        }
    }

    pub(crate) fn default_name(&self) -> &str {
        &self.default
    }

    pub(crate) fn default_scope(&self) -> Scope {
        Scope::Named(self.default.clone())
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Domain> {
        self.by_name.get(name)
    }

    pub(crate) fn root(&self, name: &str) -> Option<&Path> {
        self.get(name).map(|domain| domain.root.as_path())
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.by_name.keys().map(String::as_str)
    }

    /// 参与裸调用合并的命名域。
    pub(crate) fn merge_domains(&self) -> impl Iterator<Item = &Domain> {
        self.by_name.values().filter(|domain| domain.merge)
    }

    /// 域的默认优先级：`work` 恒为 1，命名域取自己那条（缺省 0）。
    ///
    /// 只作兜底：文件写了 `$priority` 就以文件为准。`$priority` 对象里的 `rest`
    /// 一档对所有命名域同值，与这里无关。
    pub(crate) fn priority(&self, scope: &Scope) -> i32 {
        match scope {
            Scope::Work => 1,
            Scope::Named(name) => self.get(name).map_or(0, |domain| domain.priority),
            // 特殊文件不是别名文件，不会走到优先级判断
            Scope::Special => 1,
        }
    }

    /// 按第一个 `@` 切分：`w@ops` → `(Work, "ops")`。
    ///
    /// 全名优先：写了 `abc@` 就一定命中 `abc`，不跟 `abcde` 抢前缀。全名没命中才按
    /// 最小唯一前缀匹配；多个域同时命中返回 `None`，由 [`Self::ambiguous_prefix`] 报候选。
    pub(crate) fn parse<'a>(&self, token: &'a str) -> Option<(Scope, &'a str)> {
        let (head, rest) = token.split_once('@')?;
        if head.is_empty() {
            return None;
        }
        if let Some(scope) = self.exact(head) {
            return Some((scope, rest));
        }

        let mut hit: Option<Scope> = None;
        for (name, scope) in self.candidates() {
            if name.starts_with(head) {
                if hit.is_some() {
                    return None;
                }
                hit = Some(scope);
            }
        }
        hit.map(|scope| (scope, rest))
    }

    /// 全名：`work` / `special` / 表里的域名。
    fn exact(&self, head: &str) -> Option<Scope> {
        match head {
            "work" => Some(Scope::Work),
            "special" => Some(Scope::Special),
            name => self
                .by_name
                .contains_key(name)
                .then(|| Scope::Named(name.to_string())),
        }
    }

    /// 参与前缀匹配的域名：内置两个加上表里的每个命名域。
    fn candidates(&self) -> impl Iterator<Item = (&str, Scope)> + '_ {
        std::iter::once(("work", Scope::Work))
            .chain(std::iter::once(("special", Scope::Special)))
            .chain(
                self.by_name
                    .values()
                    .map(|domain| (domain.name.as_str(), Scope::Named(domain.name.clone()))),
            )
    }

    /// `@` 左侧是多个域名的前缀时，返回 `(前缀, 候选域名)`。
    ///
    /// 只在报错路径上用：`parse` 对歧义与未知一律返回 `None`，不区分两者。
    pub(crate) fn ambiguous_prefix<'a>(
        &'a self,
        token: &'a str,
    ) -> Option<(&'a str, Vec<&'a str>)> {
        let (head, _) = token.split_once('@')?;
        if head.is_empty() || self.exact(head).is_some() {
            return None;
        }
        let matches: Vec<&str> = self
            .candidates()
            .filter(|(name, _)| name.starts_with(head))
            .map(|(name, _)| name)
            .collect();
        (matches.len() > 1).then_some((head, matches))
    }

    /// `@` 左侧是非空 ASCII 字母、却没解析成域时返回那段。
    ///
    /// 路径（`./dir@2`）与带数字的名字不算域名形态，交回普通查找。
    pub(crate) fn unknown_prefix<'a>(&self, token: &'a str) -> Option<&'a str> {
        if self.parse(token).is_some() || self.ambiguous_prefix(token).is_some() {
            return None;
        }
        let (head, _) = token.split_once('@')?;
        (!head.is_empty() && head.bytes().all(|byte| byte.is_ascii_alphabetic())).then_some(head)
    }

    /// 帮助与报错里的完整域名列表：`work@, alias@, special@`。
    pub(crate) fn tokens(&self) -> String {
        let mut items = vec![Scope::Work.token()];
        items.extend(self.names().map(|name| format!("{}@", name)));
        items.push(Scope::Special.token());
        items.join(", ")
    }

    /// 表里的每个域，按名字排序。
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Domain> {
        self.by_name.values()
    }

    /// 插一条；同名（`alias`）覆盖已有的那条。
    pub(crate) fn insert(&mut self, name: &str, root: PathBuf, merge: bool, priority: i32) {
        // 同名内置域会让 `exact` 永远先命中内置的那个，注册的域不可达
        debug_assert!(
            name != "work" && name != "special",
            "domain name collides with a built-in domain"
        );
        self.by_name.insert(
            name.to_string(),
            Domain {
                name: name.to_string(),
                root,
                priority,
                merge,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domains() -> Domains {
        Domains::with_default(DEFAULT_DOMAIN, PathBuf::from("/home/u/.byk/alias"))
    }

    #[test]
    fn parses_builtins_with_unique_prefixes() {
        for typed in ["w@ops", "wo@ops", "wor@ops", "work@ops"] {
            assert_eq!(
                domains().parse(typed),
                Some((Scope::Work, "ops")),
                "{typed}"
            );
        }
        assert_eq!(
            domains().parse("a@ops"),
            Some((Scope::Named("alias".into()), "ops"))
        );
        assert_eq!(
            domains().parse("s@config"),
            Some((Scope::Special, "config"))
        );
    }

    #[test]
    fn named_domains_share_the_prefix_rule() {
        let mut domains = domains();
        domains.insert("proj", PathBuf::from("/work/proj"), false, 0);

        assert_eq!(
            domains.parse("proj@build"),
            Some((Scope::Named("proj".into()), "build"))
        );
        assert_eq!(
            domains.parse("pr@build"),
            Some((Scope::Named("proj".into()), "build"))
        );
    }

    #[test]
    fn full_name_wins_over_a_longer_domain() {
        let mut domains = domains();
        domains.insert("abc", PathBuf::from("/a/abc"), true, 0);
        domains.insert("abcde", PathBuf::from("/a/abcde"), true, 0);

        // 全名不参与前缀竞争：`abc@` 命中 abc，`abcd@` 才落到 abcde
        assert_eq!(
            domains.parse("abc@x"),
            Some((Scope::Named("abc".into()), "x"))
        );
        assert_eq!(
            domains.parse("abcd@x"),
            Some((Scope::Named("abcde".into()), "x"))
        );
        assert_eq!(
            domains.parse("abcde@x"),
            Some((Scope::Named("abcde".into()), "x"))
        );
    }

    #[test]
    fn ambiguous_prefix_reports_the_candidates() {
        let mut domains = domains();
        domains.insert("abc", PathBuf::from("/a/abc"), true, 0);
        domains.insert("abcde", PathBuf::from("/a/abcde"), true, 0);

        assert_eq!(domains.parse("ab@x"), None);
        assert_eq!(
            domains.ambiguous_prefix("ab@x"),
            Some(("ab", vec!["abc", "abcde"]))
        );
        // 歧义不是「未知」，别让 unknown_prefix 抢先报错
        assert_eq!(domains.unknown_prefix("ab@x"), None);
        // 全名和唯一前缀都不算歧义
        assert_eq!(domains.ambiguous_prefix("abc@x"), None);
        assert_eq!(domains.ambiguous_prefix("abcd@x"), None);
    }

    #[test]
    fn keeps_the_rest_verbatim() {
        assert_eq!(domains().parse("work@"), Some((Scope::Work, "")));
        assert_eq!(
            domains().parse("work@.build"),
            Some((Scope::Work, ".build"))
        );
        assert_eq!(
            domains().parse("alias@.build"),
            Some((Scope::Named("alias".into()), ".build"))
        );
    }

    #[test]
    fn rejects_non_domain_heads() {
        let domains = domains();
        assert_eq!(domains.parse("@ops"), None);
        assert_eq!(domains.parse("@@ops"), None);
        assert_eq!(domains.parse("ops"), None);
        assert_eq!(domains.parse("gla@ops"), None);
        assert_eq!(domains.parse("WORK@ops"), None);
        assert_eq!(domains.parse("hello@123"), None);
        assert_eq!(domains.parse("./dir@2"), None);
    }

    #[test]
    fn reports_only_domain_shaped_heads() {
        let domains = domains();
        assert_eq!(domains.unknown_prefix("gla@ops"), Some("gla"));
        assert_eq!(domains.unknown_prefix("hello@123"), Some("hello"));
        assert_eq!(domains.unknown_prefix("work@ops"), None);
        assert_eq!(domains.unknown_prefix("./dir@2"), None);
        assert_eq!(domains.unknown_prefix("C:\\a@b"), None);
        assert_eq!(domains.unknown_prefix("@ops"), None);
        assert_eq!(domains.unknown_prefix("ops"), None);
    }

    #[test]
    fn lists_every_domain() {
        assert_eq!(domains().tokens(), "work@, alias@, special@");
    }

    #[test]
    fn work_outranks_named_domains_by_default() {
        let domains = domains();
        assert_eq!(domains.priority(&Scope::Work), 1);
        assert_eq!(domains.priority(&Scope::Named("alias".into())), 0);
    }

    #[test]
    fn a_domain_can_carry_its_own_default_priority() {
        let mut domains = domains();
        domains.insert("proj", PathBuf::from("/work/proj"), true, 7);

        assert_eq!(domains.priority(&Scope::Named("proj".into())), 7);
        // 别的域不受影响
        assert_eq!(domains.priority(&Scope::Named("alias".into())), 0);
    }

    #[test]
    fn roots_come_from_the_table() {
        let domains = domains();
        assert_eq!(domains.root("alias"), Some(Path::new("/home/u/.byk/alias")));
        assert_eq!(domains.root("missing"), None);
    }

    #[test]
    fn parses_domain_entries_in_both_shapes() {
        let dir = tempfile::tempdir().unwrap();
        let raw = serde_json::json!({
            "proj": dir.path(),
            "dot": {"path": dir.path(), "merge": true, "priority": 5}
        });

        let (specs, warnings) = parse_domains(Some(&raw));

        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(specs.len(), 2);
        let proj = specs.iter().find(|spec| spec.name == "proj").unwrap();
        assert_eq!(proj.root, dir.path());
        // 字符串是「只给根」的简写：不合并、优先级 0
        assert!(!proj.merge);
        assert_eq!(proj.priority, 0);
        let dot = specs.iter().find(|spec| spec.name == "dot").unwrap();
        assert!(dot.merge);
        assert_eq!(dot.priority, 5);
    }

    #[test]
    fn an_object_without_merge_does_not_join_bare_lookups() {
        let dir = tempfile::tempdir().unwrap();
        let raw = serde_json::json!({"proj": {"path": dir.path()}});

        let (specs, warnings) = parse_domains(Some(&raw));

        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!specs[0].merge);
        assert_eq!(specs[0].priority, 0);
    }

    #[test]
    fn the_default_domain_always_merges() {
        let dir = tempfile::tempdir().unwrap();
        let raw = serde_json::json!({"alias": {"path": dir.path(), "merge": false}});

        let (specs, warnings) = parse_domains(Some(&raw));

        assert_eq!(specs.len(), 1);
        assert!(specs[0].merge, "默认域不能退出合并");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("always joins bare lookups"));
    }

    #[test]
    fn rejects_an_object_without_a_path_and_a_bad_priority() {
        let dir = tempfile::tempdir().unwrap();
        let raw = serde_json::json!({
            "nopath": {"merge": true},
            "badprio": {"path": dir.path(), "priority": "high"}
        });

        let (specs, warnings) = parse_domains(Some(&raw));

        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "badprio");
        assert_eq!(specs[0].priority, 0);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("needs a string `path`")));
        assert!(warnings.iter().any(|w| w.contains("non-number `priority`")));
    }

    #[test]
    fn skips_entries_with_bad_names() {
        let raw = serde_json::json!({"Proj": "/work/p", "2fast": "/work/f", "work": "/work/w"});

        let (specs, warnings) = parse_domains(Some(&raw));

        assert!(specs.is_empty());
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }

    #[test]
    fn skips_relative_paths_but_keeps_missing_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing");
        let raw = serde_json::json!({
            "rel": "work/proj",
            "gone": missing.clone()
        });

        let (specs, warnings) = parse_domains(Some(&raw));

        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "gone");
        assert_eq!(specs[0].root, missing);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("absolute")));
        assert!(warnings.iter().any(|w| w.contains("missing directory")));
    }

    #[test]
    fn rejects_a_domains_value_that_is_not_an_object() {
        let raw = serde_json::json!(["proj"]);

        let (specs, warnings) = parse_domains(Some(&raw));

        assert!(specs.is_empty());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn missing_domains_key_is_silent() {
        let (specs, warnings) = parse_domains(None);
        assert!(specs.is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn validates_domain_names() {
        assert!(validate_domain_name("proj"));
        assert!(validate_domain_name("proj-2_x"));
        assert!(!validate_domain_name(""));
        assert!(!validate_domain_name("Proj"));
        assert!(!validate_domain_name("2proj"));
        assert!(!validate_domain_name("pro j"));
        assert!(!validate_domain_name("proj.x"));
    }
}
