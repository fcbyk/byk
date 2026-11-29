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

/// 默认域的名字：CLI 别名目录。
///
/// 代码里没有第二处硬编码它，但它不是「改了就没事」：它同时是 `$priority` 里代表
/// 「所有命名域」的键，改名会改到用户配置。那处的语义与域名无关，别把两者混为一谈。
pub(crate) const DEFAULT_DOMAIN: &str = "global";

/// 一个命名域。
pub(crate) struct Domain {
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    /// 是否参与裸调用的合并空间。
    pub(crate) merge: bool,
}

/// 命名域注册表；`work` / `special` 不在其中。
pub(crate) struct Domains {
    by_name: BTreeMap<String, Domain>,
    default: String,
}

impl Domains {
    /// 只带默认域的注册表；默认域参与合并。
    pub(crate) fn with_default(name: &str, root: PathBuf) -> Self {
        let mut by_name = BTreeMap::new();
        by_name.insert(
            name.to_string(),
            Domain {
                name: name.to_string(),
                root,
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

    /// 域的默认优先级：`work` 恒为 1，命名域一律 0。
    ///
    /// 命名域之间没有优先级差异——`$priority` 只按身份分档（`work` / 其余），
    /// 不按域名分档，所以加域不需要用户改配置。
    pub(crate) fn priority(&self, scope: &Scope) -> i32 {
        match scope {
            Scope::Work => 1,
            Scope::Named(_) => 0,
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

    /// 帮助与报错里的完整域名列表：`work@, global@, special@`。
    pub(crate) fn tokens(&self) -> String {
        let mut items = vec![Scope::Work.token()];
        items.extend(self.names().map(|name| format!("{}@", name)));
        items.push(Scope::Special.token());
        items.join(", ")
    }

    #[cfg(test)]
    pub(crate) fn insert(&mut self, name: &str, root: PathBuf, merge: bool) {
        // 同名内置域会让 `exact` 永远先命中内置的那个，注册的域不可达
        debug_assert!(
            name != "work" && name != "special",
            "domain name collides with a built-in scope"
        );
        self.by_name.insert(
            name.to_string(),
            Domain {
                name: name.to_string(),
                root,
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
    fn named_domains_share_the_prefix_rule() {
        let mut domains = domains();
        domains.insert("proj", PathBuf::from("/work/proj"), false);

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
        domains.insert("abc", PathBuf::from("/a/abc"), true);
        domains.insert("abcde", PathBuf::from("/a/abcde"), true);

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
        domains.insert("abc", PathBuf::from("/a/abc"), true);
        domains.insert("abcde", PathBuf::from("/a/abcde"), true);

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
