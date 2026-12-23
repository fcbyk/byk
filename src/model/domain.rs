//! 文件域：只有两个固定域——`work`（当前目录）与 `alias`（CLI 主目录下的别名目录）。
//!
//! 两者都参与裸调用的合并空间，根目录固定，不能通过配置修改或新增域。
//! `work` 不是目录域，不进表——它的根随调用目录变；`Domains` 只记录 `alias` 的根。
//!
//! 域名解析对两个域一视同仁：全名永远命中自己，否则按最小唯一前缀（`w@` / `a@`）。

use std::path::{Path, PathBuf};

use super::scope::Scope;
use crate::i18n::tr;

/// 默认域的名字：CLI 别名目录。改这个名字只影响用户可见写法——代码里没有第二处硬编码。
pub(crate) const DEFAULT_DOMAIN: &str = "alias";

/// 一行的域说明：`--scope` 的 `Domains:` 段与首词补全共用，避免两处文案漂移。
pub(crate) fn domain_description(name: &str) -> &'static str {
    match name {
        "work" => tr!(
            "Alias files in the current directory",
            "当前目录下的别名文件"
        ),
        _ => tr!("Alias files under the CLI home", "CLI 主目录下的别名文件"),
    }
}

/// 命名域注册表；只有固定的默认域 `alias`，`work` 不在其中。
pub(crate) struct Domains {
    alias_root: PathBuf,
}

impl Domains {
    /// 用默认域（`alias`）的根建表；根固定，不能改。
    pub(crate) fn new(alias_root: PathBuf) -> Self {
        Self { alias_root }
    }

    pub(crate) fn default_scope(&self) -> Scope {
        Scope::Named(DEFAULT_DOMAIN.to_string())
    }

    pub(crate) fn root(&self, name: &str) -> Option<&Path> {
        (name == DEFAULT_DOMAIN).then_some(self.alias_root.as_path())
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(DEFAULT_DOMAIN)
    }

    /// 按第一个 `@` 切分：`w@ops` → `(Work, "ops")`。
    ///
    /// 全名优先：写了 `work@` / `alias@` 就一定命中自己。全名没命中才按最小唯一前缀
    /// 匹配；多个域同时命中返回 `None`。
    pub(crate) fn parse<'a>(&self, token: &'a str) -> Option<(Scope, &'a str)> {
        let (head, rest) = token.split_once('@')?;
        if head.is_empty() {
            return None;
        }
        self.exact(head)
            .or_else(|| self.prefix(head))
            .map(|scope| (scope, rest))
    }

    /// 全名：`work` / `alias`。
    fn exact(&self, head: &str) -> Option<Scope> {
        if head == "work" {
            Some(Scope::Work)
        } else if head == DEFAULT_DOMAIN {
            Some(Scope::Named(DEFAULT_DOMAIN.to_string()))
        } else {
            None
        }
    }

    /// 最小唯一前缀匹配：`w` → work，`a` → alias。
    fn prefix(&self, head: &str) -> Option<Scope> {
        let mut hit: Option<Scope> = None;
        for (name, scope) in [
            ("work", Scope::Work),
            (DEFAULT_DOMAIN, Scope::Named(DEFAULT_DOMAIN.to_string())),
        ] {
            if name.starts_with(head) {
                if hit.is_some() {
                    return None;
                }
                hit = Some(scope);
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domains() -> Domains {
        Domains::new(PathBuf::from("/home/u/.byk/alias"))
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
        for typed in ["a@ops", "al@ops", "alias@ops"] {
            assert_eq!(
                domains().parse(typed),
                Some((Scope::Named("alias".into()), "ops")),
                "{typed}"
            );
        }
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
        assert_eq!(domains.parse("proj@build"), None);
    }

    #[test]
    fn roots_come_from_the_table() {
        let domains = domains();
        assert_eq!(domains.root("alias"), Some(Path::new("/home/u/.byk/alias")));
        assert_eq!(domains.root("work"), None);
        assert_eq!(domains.root("missing"), None);
        assert_eq!(domains.names().collect::<Vec<_>>(), vec!["alias"]);
    }
}
