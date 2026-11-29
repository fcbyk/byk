//! 别名文件 key 的构建规则。
//!
//! key 文本只有本模块写；其余代码判断归属走 `AliasFile.scope`，不自己比字符串。

use super::Scope;

/// 构建文件 key：`<域名>@<stem>`，空 stem 为 `<域名>@`。
pub(crate) fn build_file_key(stem: &str, scope: &Scope) -> String {
    format!("{}{}", scope.token(), stem)
}

/// key 是否指向匿名文件。stem 不含 `@`，所以以 `@` 结尾即空 stem。
pub(crate) fn is_anonymous_key(key: &str) -> bool {
    key.ends_with('@')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn global() -> Scope {
        Scope::Named("global".into())
    }

    #[test]
    fn build_key_for_every_domain() {
        assert_eq!(build_file_key("", &Scope::Work), "work@");
        assert_eq!(build_file_key("", &global()), "global@");
        assert_eq!(build_file_key("release", &Scope::Work), "work@release");
        assert_eq!(build_file_key("release", &global()), "global@release");
    }

    #[test]
    fn detects_anonymous_keys() {
        assert!(is_anonymous_key("work@"));
        assert!(is_anonymous_key("global@"));
        assert!(!is_anonymous_key("work@ops"));
        assert!(!is_anonymous_key("global@ops"));
    }
}
