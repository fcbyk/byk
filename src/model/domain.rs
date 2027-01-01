//! 文件域解析：只有 `work` 与 `alias` 两个固定域。
//!
//! 全名永远命中自己，否则按最小唯一前缀（`w@`、`a@`）。两个域首字母不同，前缀不会
//! 歧义；`@` 左侧是非空 ASCII 字母却没命中时由 [`unknown_prefix`] 认出来，交给报错路径。

use super::scope::Scope;

/// 参与前缀匹配的域：内置的 `work` 与 `alias`。
const CANDIDATES: [(&str, Scope); 2] = [("work", Scope::Work), ("alias", Scope::Alias)];

/// 按第一个 `@` 切分：`w@ops` → `(Work, "ops")`。
///
/// 全名优先：写了 `work@` 就一定命中 `work`；全名没命中才按最小唯一前缀匹配。
pub(crate) fn parse(token: &str) -> Option<(Scope, &str)> {
    let (head, rest) = token.split_once('@')?;
    if head.is_empty() {
        return None;
    }
    if let Some((_, scope)) = CANDIDATES.iter().find(|(name, _)| *name == head) {
        return Some((*scope, rest));
    }

    let mut hit: Option<Scope> = None;
    for (name, scope) in CANDIDATES {
        if name.starts_with(head) {
            if hit.is_some() {
                return None;
            }
            hit = Some(scope);
        }
    }
    hit.map(|scope| (scope, rest))
}

/// `@` 左侧是非空 ASCII 字母、却没解析成域时返回那段。
///
/// 路径（`./dir@2`）与带数字的名字不算域名形态，交回普通查找。
pub(crate) fn unknown_prefix(token: &str) -> Option<&str> {
    if parse(token).is_some() {
        return None;
    }
    let (head, _) = token.split_once('@')?;
    (!head.is_empty() && head.bytes().all(|byte| byte.is_ascii_alphabetic())).then_some(head)
}

/// 帮助与报错里的完整域名列表：`work@, alias@`。
pub(crate) fn tokens() -> String {
    Scope::ALL
        .iter()
        .map(|scope| scope.token())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_builtins_with_unique_prefixes() {
        for typed in ["w@ops", "wo@ops", "wor@ops", "work@ops"] {
            assert_eq!(parse(typed), Some((Scope::Work, "ops")), "{typed}");
        }
        for typed in ["a@ops", "al@ops", "ali@ops", "alias@ops"] {
            assert_eq!(parse(typed), Some((Scope::Alias, "ops")), "{typed}");
        }
    }

    #[test]
    fn full_names_win_over_prefixes() {
        assert_eq!(parse("work@"), Some((Scope::Work, "")));
        assert_eq!(parse("alias@"), Some((Scope::Alias, "")));
        assert_eq!(parse("work@run"), Some((Scope::Work, "run")));
        assert_eq!(parse("alias@ops"), Some((Scope::Alias, "ops")));
    }

    #[test]
    fn rejects_empty_and_unknown_heads() {
        assert_eq!(parse("@ops"), None);
        assert_eq!(parse("ops"), None);
        assert_eq!(parse("proj@ops"), None);
        assert_eq!(parse("work@a@b"), Some((Scope::Work, "a@b")));
    }

    #[test]
    fn unknown_prefix_only_recognizes_letter_heads() {
        assert_eq!(unknown_prefix("proj@ops"), Some("proj"));
        assert_eq!(unknown_prefix("w@ops"), None);
        assert_eq!(unknown_prefix("alias@ops"), None);
        assert_eq!(unknown_prefix("./dir@2"), None);
        assert_eq!(unknown_prefix("ops"), None);
    }

    #[test]
    fn tokens_list_both_domains() {
        assert_eq!(tokens(), "work@, alias@");
    }
}
