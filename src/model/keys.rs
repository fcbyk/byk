//! 别名文件 key 的构建规则。
//!
//! key 文本只有本模块写；其余代码判断归属走 `AliasFile.scope`，不自己比字符串。

use super::Scope;

/// 构建文件 key：`<域名>@<stem>`，空 stem 为 `<域名>@`。
pub(crate) fn build_file_key(stem: &str, scope: &Scope) -> String {
    format!("{}{}", scope.token(), stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias() -> Scope {
        Scope::Named("alias".into())
    }

    #[test]
    fn build_key_for_every_domain() {
        assert_eq!(build_file_key("", &Scope::Work), "work@");
        assert_eq!(build_file_key("", &alias()), "alias@");
        assert_eq!(build_file_key("release", &Scope::Work), "work@release");
        assert_eq!(build_file_key("release", &alias()), "alias@release");
    }
}
