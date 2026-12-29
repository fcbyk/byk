//! 一次解析的结果：`@` 左边是哪个域。
//!
//! 只有两个域：`work`（当前目录）与 `alias`（CLI 主目录下的全局别名目录
//! `~/.byk/alias/`）。两个域都可以写唯一最小前缀：`w@` / `wo@` / `wor@` → `work@`，
//! `a@` / `al@` / `ali@` / `alia@` → `alias@`。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// 当前工作目录
    Work,
    /// 全局别名目录 `~/.byk/alias/`
    Alias,
}

impl Scope {
    pub(crate) const ALL: [Scope; 2] = [Scope::Work, Scope::Alias];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Alias => "alias",
        }
    }

    /// 完整写法，用于拼 key 与提示文案。
    pub(crate) fn token(self) -> String {
        format!("{}@", self.name())
    }

    /// 按第一个 `@` 切分：`w@ops` → `(Work, "ops")`。
    ///
    /// 全名与唯一最小前缀都命中；剩余部分原样返回，不做校验。
    pub(crate) fn parse(token: &str) -> Option<(Scope, &str)> {
        let (head, rest) = token.split_once('@')?;
        Self::from_head(head).map(|scope| (scope, rest))
    }

    /// 全部域名字：`["work", "alias"]`。
    pub(crate) fn names() -> [&'static str; 2] {
        Self::ALL.map(Self::name)
    }

    /// 帮助与报错里的完整域名列表：`work@, alias@`。
    pub(crate) fn tokens() -> String {
        Self::ALL
            .iter()
            .map(|scope| scope.token())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `@` 左侧是非空 ASCII 字母、却没解析成域时返回那段。
    ///
    /// 路径（`./dir@2`）与带数字的名字不算域名形态，交回普通查找。
    pub(crate) fn unknown_prefix(token: &str) -> Option<&str> {
        if Self::parse(token).is_some() {
            return None;
        }
        let (head, _) = token.split_once('@')?;
        (!head.is_empty() && head.bytes().all(|byte| byte.is_ascii_alphabetic())).then_some(head)
    }

    fn from_head(head: &str) -> Option<Scope> {
        if head.is_empty() {
            return None;
        }
        let mut matches = Self::ALL
            .into_iter()
            .filter(|scope| scope.name().starts_with(head));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_domains_with_unique_prefixes() {
        for typed in ["w@ops", "wo@ops", "wor@ops", "work@ops"] {
            assert_eq!(Scope::parse(typed), Some((Scope::Work, "ops")), "{typed}");
        }
        for typed in ["a@ops", "al@ops", "ali@ops", "alia@ops", "alias@ops"] {
            assert_eq!(Scope::parse(typed), Some((Scope::Alias, "ops")), "{typed}");
        }
    }

    #[test]
    fn keeps_the_rest_verbatim() {
        assert_eq!(Scope::parse("work@"), Some((Scope::Work, "")));
        assert_eq!(Scope::parse("work@.build"), Some((Scope::Work, ".build")));
        assert_eq!(Scope::parse("alias@.build"), Some((Scope::Alias, ".build")));
    }

    #[test]
    fn rejects_non_domain_heads() {
        assert_eq!(Scope::parse("@ops"), None);
        assert_eq!(Scope::parse("@@ops"), None);
        assert_eq!(Scope::parse("ops"), None);
        assert_eq!(Scope::parse("gla@ops"), None);
        assert_eq!(Scope::parse("WORK@ops"), None);
        assert_eq!(Scope::parse("hello@123"), None);
        assert_eq!(Scope::parse("./dir@2"), None);
    }

    #[test]
    fn reports_only_domain_shaped_heads() {
        assert_eq!(Scope::unknown_prefix("gla@ops"), Some("gla"));
        assert_eq!(Scope::unknown_prefix("hello@123"), Some("hello"));
        assert_eq!(Scope::unknown_prefix("work@ops"), None);
        assert_eq!(Scope::unknown_prefix("./dir@2"), None);
        assert_eq!(Scope::unknown_prefix("C:\\a@b"), None);
        assert_eq!(Scope::unknown_prefix("@ops"), None);
        assert_eq!(Scope::unknown_prefix("ops"), None);
    }

    #[test]
    fn lists_every_domain() {
        assert_eq!(Scope::tokens(), "work@, alias@");
    }
}
