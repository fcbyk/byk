//! 文件域：名字到根目录的注册表。
//!
//! `work` 与 `special` 不是目录域，不进表——前者根随调用目录变，后者根本不对应文件目录。
//! 其余（现在只有默认域）都是表里的一条，加域只需往表里插一条。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::scope::Scope;

/// 默认域的名字：CLI 别名目录。改这个名字不会影响其他代码。
pub(crate) const DEFAULT_DOMAIN: &str = "global";

/// 一个命名域。
pub(crate) struct Domain {
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    /// 文件级 `$priority` 缺省时用的值；`work` 固定 1，不在这里。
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
    /// 只带默认域的注册表；默认域参与合并，优先级 0。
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

    /// 域的默认优先级：`work` 恒为 1，命名域取自己的值。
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
    /// 内置域与默认域保留唯一前缀写法（`w@`、`s@`、`g@`），其他命名域只认全名——
    /// 这样以后加域不会改变已有写法的含义。
    pub(crate) fn parse<'a>(&self, token: &'a str) -> Option<(Scope, &'a str)> {
        let (head, rest) = token.split_once('@')?;
        if head.is_empty() {
            return None;
        }

        let candidates = [
            ("work", Scope::Work),
            ("special", Scope::Special),
            (self.default.as_str(), self.default_scope()),
        ];
        let mut hit: Option<Scope> = None;
        for (name, scope) in candidates {
            if name.starts_with(head) {
                if hit.is_some() {
                    return None;
                }
                hit = Some(scope);
            }
        }

        if hit.is_none() {
            hit = self
                .by_name
                .get(head)
                .map(|domain| Scope::Named(domain.name.clone()));
        }

        hit.map(|scope| (scope, rest))
    }

    /// `@` 左侧是非空 ASCII 字母、却没解析成域时返回那段。
    ///
    /// 路径（`./dir@2`）与带数字的名字不算域名形态，交回普通查找。
    pub(crate) fn unknown_prefix<'a>(&self, token: &'a str) -> Option<&'a str> {
        if self.parse(token).is_some() {
            return None;
        }
        let (head, _) = token.split_once('@')?;
        (!head.is_empty() && head.bytes().all(|byte| byte.is_ascii_alphabetic())).then_some(head)
    }

    /// 帮助与报错里的完整域名列表：`work@, global@, special@`。
    pub(crate) fn tokens(&self) -> String {
        let mut items = vec![Scope::Work.token()];
        items.extend(self.names().map(|name| format!("{}@", name)));
        items.push(Scope::Special.token());
        items.join(", ")
    }

    #[cfg(test)]
    pub(crate) fn insert(&mut self, name: &str, root: PathBuf, priority: i32, merge: bool) {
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
            domains().parse("g@ops"),
            Some((Scope::Named("global".into()), "ops"))
        );
        assert_eq!(
            domains().parse("s@config"),
            Some((Scope::Special, "config"))
        );
    }

    #[test]
    fn named_domains_match_by_full_name() {
        let mut domains = domains();
        domains.insert("proj", PathBuf::from("/work/proj"), 0, false);

        assert_eq!(
            domains.parse("proj@build"),
            Some((Scope::Named("proj".into()), "build"))
        );
        // 命名域不做前缀匹配
        assert_eq!(domains.parse("pr@build"), None);
    }

    #[test]
    fn keeps_the_rest_verbatim() {
        assert_eq!(domains().parse("work@"), Some((Scope::Work, "")));
        assert_eq!(
            domains().parse("work@.build"),
            Some((Scope::Work, ".build"))
        );
        assert_eq!(
            domains().parse("global@.build"),
            Some((Scope::Named("global".into()), ".build"))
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
        assert_eq!(domains().tokens(), "work@, global@, special@");
    }

    #[test]
    fn work_outranks_named_domains_by_default() {
        let domains = domains();
        assert_eq!(domains.priority(&Scope::Work), 1);
        assert_eq!(domains.priority(&Scope::Named("global".into())), 0);
    }

    #[test]
    fn roots_come_from_the_table() {
        let domains = domains();
        assert_eq!(
            domains.root("global"),
            Some(Path::new("/home/u/.byk/alias"))
        );
        assert_eq!(domains.root("missing"), None);
    }
}
