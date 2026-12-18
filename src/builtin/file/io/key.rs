//! 别名 key 的公共校验：点号分段、保留前缀与 `_` 元数据。

use crate::i18n::{tr, trf};

pub(crate) fn validate(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err(tr!("Alias key must not be empty", "别名 key 不能为空").to_string());
    }
    if key.starts_with('-') {
        return Err(tr!(
            "Alias key must not start with '-'\nHint: place the alias key before options",
            "别名 key 不能以 '-' 开头\n提示：把别名 key 写在选项之前"
        )
        .to_string());
    }
    for segment in key.split('.') {
        if segment.is_empty() {
            return Err(trf!(
                "Invalid alias key: {:?} has an empty segment",
                "别名 key 无效：{:?} 含空段",
                key
            ));
        }
        if segment.contains('@') {
            return Err(trf!(
                "Invalid alias key: {:?} contains `@`",
                "别名 key 无效：{:?} 含 `@`",
                key
            ));
        }
        if segment.contains(' ') {
            return Err(trf!(
                "Invalid alias key: {:?} contains a space",
                "别名 key 无效：{:?} 含空格",
                key
            ));
        }
        if segment.starts_with('_') {
            return Err(trf!(
                "Invalid alias key: {:?} is a metadata field\nHint: remove metadata with `byk -c file <file> set <key> --unset <fields>`",
                "别名 key 无效：{:?} 是元数据字段\n提示：用 `byk -c file <文件> set <key> --unset <字段>` 移除元数据",
                segment
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_dotted_keys() {
        assert!(validate("build").is_ok());
        assert!(validate("web.deploy").is_ok());
        assert!(validate("a$b").is_ok());
    }

    #[test]
    fn accepts_underscore_after_the_first_character() {
        assert!(validate("my_alias").is_ok());
        assert!(validate("web.deploy_prod").is_ok());
    }

    #[test]
    fn rejects_top_level_leading_underscore() {
        let err = validate("_build").unwrap_err();
        assert!(err.contains("is a metadata field"));
    }

    #[test]
    fn rejects_empty_key() {
        assert_eq!(validate("").unwrap_err(), "Alias key must not be empty");
    }

    #[test]
    fn rejects_leading_dash() {
        let err = validate("-build").unwrap_err();
        assert!(err.starts_with("Alias key must not start with '-'"));
        assert!(err.contains("before options"));
    }

    #[test]
    fn rejects_empty_segment() {
        assert!(validate("a..b").unwrap_err().contains("empty segment"));
        assert!(validate(".a").unwrap_err().contains("empty segment"));
        assert!(validate("a.").unwrap_err().contains("empty segment"));
    }

    #[test]
    fn rejects_at_sign() {
        assert!(validate("a@b").unwrap_err().contains("contains `@`"));
    }

    #[test]
    fn rejects_space() {
        assert!(validate("a b").unwrap_err().contains("contains a space"));
    }

    #[test]
    fn rejects_metadata_fields_with_unset_hint() {
        let err = validate("web._cwd").unwrap_err();
        assert!(err.contains("is a metadata field"));
        assert!(err.contains("byk -c file <file> set <key> --unset <fields>"));
    }
}
