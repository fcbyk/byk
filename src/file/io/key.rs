//! 别名 key 的公共校验：点号分段与保留的元数据名称。

use crate::i18n::{tr, trf};

pub(crate) fn validate(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err(tr!("Alias key must not be empty", "别名 key 不能为空").to_string());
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
        if crate::resolve::is_metadata_key(segment) {
            return Err(trf!(
                "Invalid alias key: {:?} is reserved metadata",
                "别名 key 无效：{:?} 是保留元数据名称",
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
    fn rejects_empty_key() {
        assert_eq!(validate("").unwrap_err(), "Alias key must not be empty");
    }

    #[test]
    fn accepts_leading_dash_but_reserves_metadata_names() {
        assert!(validate("-build").is_ok());
        assert!(validate("--custom").is_ok());
        assert!(validate("--cmd").is_err());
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
    fn rejects_dash_prefixed_keys() {
        let err = validate("web.--cwd").unwrap_err();
        assert!(err.contains("reserved metadata"));
    }
}
