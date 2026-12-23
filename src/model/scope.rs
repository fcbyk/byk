//! 一次解析的结果：`@` 左边是哪个域。
//!
//! 用户与文档叫它「域」（domain），代码沿用 `Scope`。现在只剩一个固定的
//! `work` 域——当前工作目录；`config`、`completion` 等内置命令不是域。

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// 当前工作目录
    Work,
}

impl Scope {
    pub(crate) fn name(&self) -> &str {
        match self {
            Scope::Work => "work",
        }
    }

    /// 完整写法，用于拼 key 与提示文案。
    pub(crate) fn token(&self) -> String {
        format!("{}@", self.name())
    }
}

/// 按第一个 `@` 切分文件地址：`work@ops` → `(Work, "ops")`。
///
/// 只认 `work` 及其非空前缀（`w@` / `wo@` / `wor@` / `work@`）；
/// 其余一律返回 `None`，包括旧默认域 `alias@`。
pub(crate) fn parse_domain(token: &str) -> Option<(Scope, &str)> {
    let (head, rest) = token.split_once('@')?;
    if head.is_empty() || !"work".starts_with(head) {
        return None;
    }
    Some((Scope::Work, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_work_and_its_prefixes() {
        for typed in ["w@ops", "wo@ops", "wor@ops", "work@ops"] {
            assert_eq!(parse_domain(typed), Some((Scope::Work, "ops")), "{typed}");
        }
    }

    #[test]
    fn keeps_the_rest_verbatim() {
        assert_eq!(parse_domain("work@"), Some((Scope::Work, "")));
        assert_eq!(parse_domain("work@.build"), Some((Scope::Work, ".build")));
    }

    #[test]
    fn rejects_non_work_heads() {
        for typed in [
            "@ops",
            "@@ops",
            "ops",
            "alias@ops",
            "a@ops",
            "gla@ops",
            "WORK@ops",
            "hello@123",
            "./dir@2",
            "proj@build",
        ] {
            assert_eq!(parse_domain(typed), None, "{typed}");
        }
    }
}
