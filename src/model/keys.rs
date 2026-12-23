//! 别名文件 key 与执行提示行里的身份文本。
//!
//! 只剩一个域——当前工作目录：文件 key 就是文件名 stem，匿名文件写 `.`。

/// 构建文件 key：`<stem>`，匿名文件为 `.`。
pub(crate) fn build_file_key(stem: &str) -> String {
    if stem.is_empty() {
        ".".to_string()
    } else {
        stem.to_string()
    }
}

/// 文件 key → 文件名 stem：`.` 是匿名文件。
pub(crate) fn stem_of_key(key: &str) -> &str {
    if key == "." { "" } else { key }
}

/// 提示行里的别名身份：`(hello).aaa.bbb`；匿名文件是 `().aaa.bbb`。
pub(crate) fn display_identity(file_key: &str, alias_path: &str) -> String {
    let file = if file_key == "." { "" } else { file_key };
    if alias_path.is_empty() {
        format!("({})", file)
    } else {
        format!("({}).{}", file, alias_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_plain_stems_with_dot_for_anonymous() {
        assert_eq!(build_file_key(""), ".");
        assert_eq!(build_file_key("release"), "release");
        assert_eq!(stem_of_key("."), "");
        assert_eq!(stem_of_key("release"), "release");
    }

    #[test]
    fn identity_wraps_the_file_in_parentheses() {
        assert_eq!(display_identity("hello", "aaa.bbb"), "(hello).aaa.bbb");
        assert_eq!(display_identity(".", "aaa.bbb"), "().aaa.bbb");
        assert_eq!(display_identity("hello", ""), "(hello)");
        assert_eq!(display_identity(".", ""), "()");
    }
}
