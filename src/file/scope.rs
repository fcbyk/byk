//! `file` 子系统内部的别名文件域：`work` 与 `alias`，以及域到来源目录的翻译。
//!
//! 只有 `file`（及其地址补全）认识域；合并空间、解析与执行都只认文件路径。

use std::path::PathBuf;

use crate::model::PathLayout;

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

/// 一个别名文件目标来源：域翻译后的目录加展示标签与创建策略。
#[derive(Clone, Debug)]
pub(crate) struct AliasSource {
    /// 展示与诊断用的来源标签（`work` / `alias`）。
    pub(crate) label: &'static str,
    /// 该来源的目录。
    pub(crate) dir: PathBuf,
    /// 新建文件前是否自动创建目录（全局别名目录可能尚未存在）。
    pub(crate) create_dir: bool,
}

impl AliasSource {
    fn work(cwd: PathBuf) -> Self {
        Self {
            label: "work",
            dir: cwd,
            create_dir: false,
        }
    }

    fn alias(dir: PathBuf) -> Self {
        Self {
            label: "alias",
            dir,
            create_dir: true,
        }
    }
}

/// 域 → 来源的唯一翻译入口：`work` 取当前目录，`alias` 取别名基础目录。
pub(crate) fn source_of(layout: &PathLayout, scope: &Scope) -> Option<AliasSource> {
    match scope {
        Scope::Work => std::env::current_dir().ok().map(AliasSource::work),
        Scope::Alias => Some(AliasSource::alias(layout.alias_dir())),
    }
}

/// 文件子系统可见的来源列表：当前目录与别名基础目录。
pub(crate) fn sources(layout: &PathLayout) -> Vec<AliasSource> {
    let mut list = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        list.push(AliasSource::work(cwd));
    }
    list.push(AliasSource::alias(layout.alias_dir()));
    list
}

/// 构建文件标签：`<来源标签>@<stem>`，空 stem 为 `<来源标签>@`。
pub(crate) fn build_file_label(stem: &str, source_label: &str) -> String {
    format!("{}@{}", source_label, stem)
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

#[cfg(test)]
mod source_tests {
    use super::*;

    #[test]
    fn sources_cover_work_and_the_alias_base_directory() {
        let layout = PathLayout::with_name("fcbyk_test_file_scope1");
        let sources = sources(&layout);

        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].label, "work");
        assert_eq!(sources[1].label, "alias");
        assert_eq!(sources[1].dir, layout.alias_dir());
        assert!(sources[1].create_dir);
    }

    #[test]
    fn source_of_maps_alias_to_base_and_work_to_cwd() {
        let layout = PathLayout::with_name("fcbyk_test_file_scope2");
        assert_eq!(
            source_of(&layout, &Scope::Alias).map(|source| source.dir),
            Some(layout.alias_dir())
        );
        assert!(source_of(&layout, &Scope::Work).is_some());
    }

    #[test]
    fn builds_label_for_every_source() {
        assert_eq!(build_file_label("", "work"), "work@");
        assert_eq!(build_file_label("", "alias"), "alias@");
        assert_eq!(build_file_label("release", "work"), "work@release");
        assert_eq!(build_file_label("release", "alias"), "alias@release");
    }
}
