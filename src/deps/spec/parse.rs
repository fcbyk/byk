//! `$deps` JSON 声明的语法校验。

use serde_json::Value;

use super::path::{check_src, is_drive_path};
use crate::deps::types::{Declaration, DepEntry};

/// `$deps` 顶层允许的字段；报错时按这个顺序列出。
const DEP_FIELDS: [&str; 3] = ["files", "pip", "npm"];

/// `$deps.files` 条目允许的字段；报错时按这个顺序列出。
const ENTRY_FIELDS: [&str; 6] = ["src", "to", "name", "extract", "exec", "owner"];

/// Windows 保留设备名；作为落盘文件名的主名（首段）时拒绝。
const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

// ── 语法层：`$deps` 结构校验 ────────────────────────────────────────────

/// 解析并校验 `$deps` 字段的值；返回声明。
///
/// 只回答"长得对不对"：类型、必填、互斥、未知字段、URL scheme。落点
/// 拼接、文件名推导与冲突检测留给 `plan_entries`。
pub(crate) fn parse_deps(value: &Value) -> Result<Declaration, String> {
    let Some(obj) = value.as_object() else {
        return Err("$deps must be an object".to_string());
    };

    for key in obj.keys() {
        if !DEP_FIELDS.contains(&key.as_str()) {
            return Err(format!(
                "$deps has unknown field \"{key}\"; expected \"files\", \"pip\" or \"npm\""
            ));
        }
    }

    let pip = match obj.get("pip") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(index, item)| match item {
                Value::String(text) if !text.trim().is_empty() => Ok(text.clone()),
                Value::String(_) => Err(format!("\"$deps.pip[{index}]\" must not be empty")),
                _ => Err(format!("\"$deps.pip[{index}]\" must be a string")),
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("$deps.pip must be an array of strings".to_string()),
    };

    let npm = match obj.get("npm") {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(index, item)| match item {
                Value::String(text) if !text.trim().is_empty() => Ok(text.clone()),
                Value::String(_) => Err(format!("\"$deps.npm[{index}]\" must not be empty")),
                _ => Err(format!("\"$deps.npm[{index}]\" must be a string")),
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("$deps.npm must be an array of strings".to_string()),
    };

    let files = match obj.get("files") {
        Some(Value::Array(items)) => items
            .iter()
            .enumerate()
            .map(|(index, item)| parse_entry(index, item))
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("$deps.files must be an array".to_string()),
        // files 只在声明了 pip 或 npm 时可缺省；否则 $deps 是个空声明，没有意义
        None if pip.is_empty() && npm.is_empty() => {
            return Err("$deps must name a \"files\", \"pip\" or \"npm\" array".to_string());
        }
        None => Vec::new(),
    };

    Ok(Declaration {
        doc_dir: None,
        files,
        pip,
        npm,
    })
}

fn parse_entry(index: usize, item: &Value) -> Result<DepEntry, String> {
    let fields = match item {
        Value::String(src) => {
            return parse_fields(index, |field| {
                if field == "src" {
                    Some(Value::String(src.clone()))
                } else {
                    None
                }
            });
        }
        Value::Object(fields) => fields,
        _ => {
            return Err(format!("files[{index}] must be a string or an object"));
        }
    };

    for key in fields.keys() {
        if !ENTRY_FIELDS.contains(&key.as_str()) {
            return Err(format!(
                "files[{index}]: unknown field \"{key}\"; expected {}",
                ENTRY_FIELDS
                    .iter()
                    .map(|f| format!("\"{f}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    parse_fields(index, |field| fields.get(field).cloned())
}

/// 条目字段的统一校验：字符串简写与对象写法归一后走同一条路。
fn parse_fields<F>(index: usize, read: F) -> Result<DepEntry, String>
where
    F: Fn(&str) -> Option<Value>,
{
    let string_field = |name: &str| -> Result<Option<String>, String> {
        match read(name) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("files[{index}]: \"{name}\" must be a string")),
        }
    };

    let src = string_field("src")?.ok_or_else(|| format!("files[{index}]: \"src\" is required"))?;
    if src.is_empty() {
        return Err(format!("files[{index}]: \"src\" must not be empty"));
    }
    if src.contains('\\') {
        return Err(format!(
            "files[{index}]: \"src\" must use \"/\" as the path separator"
        ));
    }
    check_src(index, &src)?;

    let to = match string_field("to")? {
        None => Vec::new(),
        Some(raw) => parse_relative_dir(index, &raw)?,
    };

    let name = match string_field("name")? {
        None => None,
        Some(raw) => {
            validate_asset_name(index, "name", &raw)?;
            Some(raw)
        }
    };

    let extract = parse_flag(index, "extract", &read)?;
    let exec = parse_flag(index, "exec", &read)?;
    let owner = parse_owner(index, string_field("owner")?)?;

    // 解压条目落点是 `<to>/<name>`：`name` 就是目录名，不能从归档文件名推导
    if extract && name.is_none() {
        return Err(format!(
            "files[{index}]: \"extract\" requires \"name\" to name the directory"
        ));
    }
    if extract && exec {
        return Err(format!(
            "files[{index}]: \"extract\" and \"exec\" cannot both be true"
        ));
    }

    Ok(DepEntry {
        index,
        src,
        to,
        name,
        extract,
        exec,
        owner,
    })
}

/// `owner` 只认本文件的顶层别名 key：单段、非空，不带 `$`、`.`、`@` 或空格。
fn parse_owner(index: usize, raw: Option<String>) -> Result<Option<String>, String> {
    let Some(owner) = raw else {
        return Ok(None);
    };
    let reject = |why: &str| format!("files[{index}]: \"owner\" {why}");

    if owner.is_empty() {
        return Err(reject("must not be empty"));
    }
    if owner.starts_with('$') {
        return Err(reject("must name an alias, not a metadata field"));
    }
    if owner.contains('.') {
        return Err(reject("must be a top-level key, not a dotted path"));
    }
    if owner.contains('@') || owner.contains(' ') {
        return Err(reject("must not contain `@` or a space"));
    }
    Ok(Some(owner))
}

fn parse_flag<F>(index: usize, field: &'static str, read: &F) -> Result<bool, String>
where
    F: Fn(&str) -> Option<Value>,
{
    match read(field) {
        None => Ok(false),
        Some(Value::Bool(flag)) => Ok(flag),
        Some(_) => Err(format!("files[{index}]: \"{field}\" must be true or false")),
    }
}

/// `to`：相对专属目录的子目录，`/` 分段，拒绝空段、`.`、`..`、反斜杠、
/// 绝对路径与 `~`。结尾的 `/` 被忽略。
fn parse_relative_dir(index: usize, raw: &str) -> Result<Vec<String>, String> {
    if raw.contains('\\') {
        return Err(format!(
            "files[{index}]: \"to\" must use \"/\" as the path separator"
        ));
    }
    if raw.starts_with('/') || is_drive_path(raw) {
        return Err(format!(
            "files[{index}]: \"to\" must be relative to the deps directory"
        ));
    }
    if raw == "~" || raw.starts_with("~/") {
        return Err(format!(
            "files[{index}]: \"to\" must not start with \"~\"; it is relative to the deps directory"
        ));
    }

    let mut segments: Vec<&str> = raw.split('/').collect();
    if segments.last() == Some(&"") {
        segments.pop();
    }

    let mut out = Vec::with_capacity(segments.len());
    for segment in segments {
        match segment {
            "" => {
                return Err(format!(
                    "files[{index}]: \"to\" must not contain an empty path segment"
                ));
            }
            "." => {
                return Err(format!(
                    "files[{index}]: \"to\" must not contain the \".\" segment"
                ));
            }
            ".." => {
                return Err(format!(
                    "files[{index}]: \"to\" must not contain the \"..\" segment"
                ));
            }
            other => out.push(other.to_string()),
        }
    }
    Ok(out)
}

/// 主名是否是 Windows 保留设备名（`CON`、`NUL`、`COM1`……）。
///
/// 文件名与 `add` 拿别名 key 当目录名时共用这一条规则。
pub(crate) fn is_windows_reserved(raw: &str) -> bool {
    let stem = raw
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    WINDOWS_RESERVED.contains(&stem.as_str())
}

/// 落盘文件名：单个路径段，允许扩展名（`.`），拒绝分隔符、控制字符、
/// 结尾空格或点，以及 Windows 保留设备名。
pub(super) fn validate_asset_name(
    index: usize,
    field: &'static str,
    raw: &str,
) -> Result<(), String> {
    let reject = |why: String| format!("files[{index}]: \"{field}\" {why}");

    if raw.is_empty() {
        return Err(reject("must not be empty".to_string()));
    }
    if raw.contains('/') {
        return Err(reject(
            "must not contain '/'; name the directory in \"to\"".to_string(),
        ));
    }
    if raw.contains('\\') {
        return Err(reject("must not contain '\\'".to_string()));
    }
    if raw == "." || raw == ".." {
        return Err(reject(format!("must not be \"{raw}\"")));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(reject("must not contain control characters".to_string()));
    }
    if raw.ends_with(' ') || raw.ends_with('.') {
        return Err(reject("must not end with a space or a dot".to_string()));
    }

    if is_windows_reserved(raw) {
        let stem = raw
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        return Err(reject(format!(
            "\"{stem}\" is a reserved device name on Windows"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn parse(files: Value) -> Result<Declaration, String> {
        parse_deps(&json!({ "files": files }))
    }

    fn entry(files: Value, index: usize) -> DepEntry {
        let mut decl = parse(files).unwrap();
        decl.files.remove(index)
    }

    #[test]
    fn string_entry_is_shorthand_for_src() {
        let entry = entry(json!(["https://example.com/tool"]), 0);
        assert_eq!(entry.src, "https://example.com/tool");
        assert!(entry.to.is_empty());
        assert_eq!(entry.name, None);
        assert!(!entry.extract && !entry.exec);
    }

    #[test]
    fn object_entry_parses_all_fields() {
        let entry = entry(
            json!([{"src": "https://example.com/t", "to": "bin/sub/", "name": "t", "exec": true}]),
            0,
        );
        assert_eq!(entry.to, vec!["bin", "sub"]);
        assert_eq!(entry.name.as_deref(), Some("t"));
        assert!(entry.exec);
    }

    #[test]
    fn owner_accepts_a_single_top_level_key() {
        let parsed = entry(json!([{"src": "https://e.com/t", "owner": "deploy"}]), 0);
        assert_eq!(parsed.owner.as_deref(), Some("deploy"));
        assert_eq!(entry(json!(["https://e.com/t"]), 0).owner, None);
    }

    #[test]
    fn owner_rejects_dotted_metadata_and_padded_keys() {
        for bad in ["", "$deps", "web.deploy", "a@b", "a b"] {
            let err = parse(json!([{"src": "https://e.com/t", "owner": bad}])).unwrap_err();
            assert!(err.contains("\"owner\""), "{bad}: {err}");
        }
    }

    #[test]
    fn missing_files_is_an_error() {
        assert_eq!(
            parse_deps(&json!({})).unwrap_err(),
            "$deps must name a \"files\", \"pip\" or \"npm\" array"
        );
    }

    #[test]
    fn pip_alone_parses_string_array() {
        let decl = parse_deps(&json!({"pip": ["requests", "click>=8.0"]})).unwrap();
        assert!(decl.files.is_empty());
        assert_eq!(
            decl.pip,
            vec!["requests".to_string(), "click>=8.0".to_string()]
        );
    }

    #[test]
    fn pip_rejects_non_array() {
        assert_eq!(
            parse_deps(&json!({"pip": "requests"})).unwrap_err(),
            "$deps.pip must be an array of strings"
        );
    }

    #[test]
    fn pip_rejects_non_string_entry() {
        assert!(
            parse_deps(&json!({"pip": [1]}))
                .unwrap_err()
                .contains("must be a string")
        );
    }

    #[test]
    fn pip_rejects_empty_entry() {
        assert!(
            parse_deps(&json!({"pip": [""]}))
                .unwrap_err()
                .contains("must not be empty")
        );
    }

    // ---------- npm ----------

    #[test]
    fn npm_alone_parses_string_array() {
        let decl = parse_deps(&json!({"npm": ["chalk", "commander@^12"]})).unwrap();
        assert!(decl.files.is_empty());
        assert!(decl.pip.is_empty());
        assert_eq!(
            decl.npm,
            vec!["chalk".to_string(), "commander@^12".to_string()]
        );
    }

    #[test]
    fn npm_rejects_non_array() {
        assert_eq!(
            parse_deps(&json!({"npm": "chalk"})).unwrap_err(),
            "$deps.npm must be an array of strings"
        );
    }

    #[test]
    fn npm_rejects_non_string_entry() {
        assert!(
            parse_deps(&json!({"npm": [1]}))
                .unwrap_err()
                .contains("must be a string")
        );
    }

    #[test]
    fn npm_rejects_empty_entry() {
        assert!(
            parse_deps(&json!({"npm": [""]}))
                .unwrap_err()
                .contains("must not be empty")
        );
    }

    // ---------- npm_package_name ----------

    #[test]
    fn unknown_top_field_is_rejected() {
        assert!(
            parse_deps(&json!({"cargo": []}))
                .unwrap_err()
                .contains("unknown field \"cargo\"")
        );
    }

    #[test]
    fn unknown_entry_field_is_rejected() {
        let err = parse(json!([{"src": "https://e.com/a", "version": 1}])).unwrap_err();
        assert!(err.contains("unknown field \"version\""), "{err}");
    }

    #[test]
    fn src_is_required_and_nonempty() {
        assert_eq!(
            parse(json!([{}])).unwrap_err(),
            "files[0]: \"src\" is required"
        );
        assert_eq!(
            parse(json!([""])).unwrap_err(),
            "files[0]: \"src\" must not be empty"
        );
    }

    #[test]
    fn src_accepts_urls_relative_and_absolute_local_paths() {
        parse(json!(["http://e.com/a"])).unwrap();
        parse(json!(["HTTPS://e.com/a"])).unwrap();
        parse(json!(["./tool"])).unwrap();
        parse(json!(["../bin/tool", "bin/tool"])).unwrap();

        if cfg!(windows) {
            parse(json!(["C:/tool"])).unwrap();
            assert!(
                parse(json!(["/abs/tool"]))
                    .unwrap_err()
                    .contains("drive letter")
            );
        } else {
            parse(json!(["/abs/tool"])).unwrap();
            assert!(
                parse(json!(["C:/tool"]))
                    .unwrap_err()
                    .contains("Windows path")
            );
        }

        assert!(
            parse(json!(["~/tool"]))
                .unwrap_err()
                .contains("must not start with \"~\"")
        );
        assert!(
            parse(json!(["//server/share"]))
                .unwrap_err()
                .contains("UNC")
        );
        assert!(parse(json!(["ftp://e.com/a"])).unwrap_err().contains("ftp"));
        assert!(parse(json!(["https:/e.com/a"])).unwrap_err().contains("//"));
    }

    #[test]
    fn base_is_no_longer_a_field() {
        let err = parse_deps(&json!({"base": "/tmp", "files": []})).unwrap_err();
        assert!(err.contains("unknown field \"base\""), "{err}");
    }

    #[test]
    fn to_rejects_escape_attempts() {
        for bad in [
            "../x", "a/../b", "a//b", "a/./b", "/abs", "~/x", "C:/x", "a\\b",
        ] {
            let err = parse(json!([{"src": "https://e.com/a", "to": bad}])).unwrap_err();
            assert!(err.contains("\"to\""), "{bad}: {err}");
        }
    }

    #[test]
    fn name_rejects_separators_and_reserved_names() {
        for bad in ["a/b", "a\\b", ".", "..", "CON", "con.exe", "x ", "x."] {
            let err = parse(json!([{"src": "https://e.com/a", "name": bad}])).unwrap_err();
            assert!(err.contains("\"name\""), "{bad}: {err}");
        }
    }

    #[test]
    fn name_allows_extensions() {
        parse(json!([{"src": "https://e.com/a", "name": "my-tool.tar.gz"}])).unwrap();
    }

    #[test]
    fn flags_must_be_boolean() {
        let err = parse(json!([{"src": "https://e.com/a", "extract": "yes"}])).unwrap_err();
        assert!(err.contains("\"extract\" must be true or false"), "{err}");
    }

    #[test]
    fn extract_requires_a_name_and_rejects_exec() {
        let err = parse(json!([{"src": "https://e.com/a", "extract": true}])).unwrap_err();
        assert!(err.contains("requires \"name\""), "{err}");

        let entry = entry(
            json!([{"src": "https://e.com/b.tar.gz", "to": "dist", "name": "pkg", "extract": true}]),
            0,
        );
        assert!(entry.extract);
        assert_eq!(entry.name.as_deref(), Some("pkg"));
        assert_eq!(entry.to, vec!["dist"]);

        let err =
            parse(json!([{"src": "https://e.com/a", "extract": true, "exec": true, "name": "x"}]))
                .unwrap_err();
        assert!(err.contains("cannot both be true"), "{err}");
    }
}
