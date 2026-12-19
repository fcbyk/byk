//! `tap:` 的 GitHub 索引路由：`byk.tap.json` 只做一层查找；clone 与 merge 共用。
//!
//! 索引永远从仓库根目录现取，不读本地缓存：`<user>/<repo>[@<ref>]/<key>` 三段缺一
//! 不可。键到目标是一对一映射：值可以是指向别名文件的仓库相对路径或完整 http(s)
//! 地址，也可以直接内联别名文件对象；目标不能再是索引——所以这里只解析一次，
//! 绝不递归。clone 的裁剪不需要知道 tap 的存在。

use serde_json::{Map, Value};

use crate::builtin::file::source::{self, Forge, Origin};
use crate::i18n::{tr, trf};
use crate::utils::json::pretty_line;

const INDEX_FILE: &str = "byk.tap.json";
const REPO_PREFIX: &str = "byk-";

/// GitHub 上的仓库名带 `byk-` 前缀，逻辑名字不带。
fn with_prefix(name: &str) -> String {
    format!("{REPO_PREFIX}{name}")
}

/// 解析后的 tap 来源：`<user>/<repo>[@<ref>]/<key>`；ref 含 `/` 时写作 `<user>/<repo>[@<ref>]#<key>`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Spec {
    user: String,
    repo: String,
    reference: String,
    pub(super) key: String,
}

impl Spec {
    /// 仓库根目录的索引地址；`HEAD` 与 `-gh` 的默认 ref 一致。
    pub(super) fn index_url(&self) -> String {
        Forge::Github.raw_url(
            &source::encode_segment(&self.user),
            &source::encode_segment(&with_prefix(&self.repo)),
            &source::encode_ref(&self.reference),
            INDEX_FILE,
        )
    }
}

pub(super) fn parse_source(raw: &str) -> Result<Spec, String> {
    // `#` 之后是 key，ref 才能含 `/`；没有 `#` 时保持 `<user>/<repo>[@<ref>]/<key>`。
    let (head, explicit_key) = match raw.split_once('#') {
        Some((head, key)) => (head, Some(key)),
        None => (raw, None),
    };

    let mut parts = head.splitn(if explicit_key.is_some() { 2 } else { 3 }, '/');
    let user = parts.next().unwrap_or("");
    let repo_ref = parts.next().unwrap_or("");
    // 键只能是最后一段；这里不按 `/` 再切，后面直接拒绝多段键。
    let old_key = parts.next().unwrap_or("");

    if source::looks_like_host(user) {
        return Err(host_error(user, &source::rest_after_host(raw)));
    }
    if user.is_empty() || user == "." || user == ".." || repo_ref.is_empty() {
        return Err(shape_error());
    }

    let (repo, reference) = match repo_ref.split_once('@') {
        Some((repo, reference)) => {
            if repo.is_empty() || reference.is_empty() || repo == "." || repo == ".." {
                return Err(shape_error());
            }
            if reference == "."
                || reference == ".."
                || reference.contains('@')
                || source::bad_ref_path(reference)
            {
                return Err(tr!("Invalid GitHub ref", "GitHub ref 无效").to_string());
            }
            (repo, reference)
        }
        None => (repo_ref, "HEAD"),
    };
    // 名字原样就是逻辑名字：`aaa/byk-bb` 是 `aaa/byk-byk-bb`，只加一次前缀
    if repo.is_empty() || repo == "." || repo == ".." {
        return Err(shape_error());
    }
    // 有 `#` 时 repo 只占一段；含 `/` 说明 key 被写在了 `#` 左边。
    if repo.contains('/') {
        return Err(shape_error());
    }
    if !valid_user(user) {
        return Err(invalid_user(user));
    }
    if !valid_repo(repo) {
        return Err(invalid_repo(repo));
    }
    let key = explicit_key.unwrap_or(old_key);
    validate_key(key)?;

    Ok(Spec {
        user: user.to_string(),
        repo: repo.to_string(),
        reference: reference.to_string(),
        key: key.to_string(),
    })
}

/// GitHub 用户名：字母、数字、连字符，不能以连字符开头或结尾，最长 39。
fn valid_user(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=39).contains(&bytes.len())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
}

/// GitHub 仓库名：字母、数字、`.`、`-`、`_`，最长 100。
fn valid_repo(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=100).contains(&bytes.len())
        && value != "."
        && value != ".."
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn invalid_user(value: &str) -> String {
    trf!(
        "Invalid GitHub tap user: {:?}\nHint: usernames use letters, digits, and hyphens, cannot start or end with a hyphen, and are at most 39 characters",
        "GitHub tap 用户名无效：{:?}\n提示：用户名只能含字母、数字和连字符，不能以连字符开头或结尾，最长 39 个字符",
        value
    )
}

fn invalid_repo(value: &str) -> String {
    trf!(
        "Invalid GitHub tap repo: {:?}\nHint: repository names use letters, digits, `.`, `-`, and `_`, up to 100 characters",
        "GitHub tap 仓库名无效：{:?}\n提示：仓库名只能含字母、数字、`.`、`-`、`_`，最长 100 个字符",
        value
    )
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key == "." || key == ".." || key.contains('/') {
        return Err(shape_error());
    }
    if key.starts_with('$') {
        return Err(trf!(
            "Tap key is reserved for metadata: {:?}\nHint: keys starting with `$` are ignored by the index",
            "Tap key 是保留的元数据字段：{:?}\n提示：索引会忽略以 `$` 开头的 key",
            key
        ));
    }
    if crate::resolve::is_metadata_key(key) {
        return Err(trf!(
            "Tap key is reserved metadata: {:?}",
            "Tap key 是保留元数据字段：{:?}",
            key
        ));
    }
    Ok(())
}

fn shape_error() -> String {
    tr!(
        "GitHub tap source must be <user>/<repo>[@<ref>]/<key>\nHint: <key> is one path segment from byk.tap.json; put `#` before it when the ref contains `/`",
        "GitHub tap 来源必须写成 <user>/<repo>[@<ref>]/<key>\n提示：<key> 是 byk.tap.json 里的单段路径；ref 含 `/` 时把 `#` 写在它前面"
    )
    .to_string()
}

fn host_error(host: &str, rest: &str) -> String {
    let mut message = trf!(
        "GitHub tap source must not include a host: {}\nHint: write <user>/<repo>[@<ref>]/<key> and leave the host out",
        "GitHub tap 来源不能包含主机名：{}\n提示：写成 <user>/<repo>[@<ref>]/<key>，去掉主机名",
        host
    );
    // 去掉主机后还得是 user/repo/key 三段，建议出去才有意义。
    if rest.split('/').count() >= 3 {
        message.push_str(&trf!("\nDid you mean `{}`?", "\n是不是想写 `{}`？", rest));
    }
    message
}

/// 索引里的 value：指针字符串，或直接内联的别名文件对象。
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Entry {
    Pointer(String),
    Inline(Value),
}

/// 从索引里取出请求的键。`$` 开头的键是索引元数据，固定元数据名称不能作为别名。
///
/// `index` 是索引的 URL，只用于报错定位。
pub(super) fn select(data: &[u8], spec: &Spec, index: &str) -> Result<Entry, String> {
    let root: Value = serde_json::from_slice(data).map_err(|e| {
        trf!(
            "Failed to parse tap index {}: {}",
            "解析 tap 索引 {} 失败：{}",
            index,
            e
        )
    })?;
    let Some(object) = root.as_object() else {
        return Err(trf!(
            "Tap index must be a JSON object: {}",
            "tap 索引必须是 JSON 对象：{}",
            index
        ));
    };

    match object.get(&spec.key) {
        Some(Value::String(value)) if !value.trim().is_empty() => {
            Ok(Entry::Pointer(value.trim().to_string()))
        }
        Some(Value::String(_)) => Err(trf!(
            "Tap entry {:?} is empty in {}",
            "tap 条目 {:?} 在 {} 中为空",
            spec.key,
            index
        )),
        Some(Value::Object(inner)) => Ok(Entry::Inline(Value::Object(inner.clone()))),
        Some(_) => Err(trf!(
            "Tap entry {:?} must be a string or an object in {}",
            "tap 条目 {:?} 在 {} 中必须是字符串或对象",
            spec.key,
            index
        )),
        None => Err(missing_key(object, spec, index)),
    }
}

fn missing_key(object: &Map<String, Value>, spec: &Spec, index: &str) -> String {
    let mut keys: Vec<&str> = object
        .keys()
        .filter(|key| !key.starts_with('$') && !crate::resolve::is_metadata_key(key))
        .map(String::as_str)
        .collect();
    keys.sort_unstable();

    let mut message = trf!(
        "Tap key not found: {:?} in {}",
        "找不到 tap key：{:?}（位于 {}）",
        spec.key,
        index
    );
    if keys.is_empty() {
        message.push_str(tr!("\nThe index has no entries", "\n索引里没有任何条目"));
        return message;
    }

    const SHOWN: usize = 20;
    let shown = keys
        .iter()
        .take(SHOWN)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    message.push_str(&trf!("\nAvailable: {}", "\n可选：{}", shown));
    if keys.len() > SHOWN {
        message.push_str(&trf!(
            ", ... ({} more)",
            "，…（还有 {} 个）",
            keys.len() - SHOWN
        ));
    }
    message
}

/// 路由结果：远程 URL 交给普通来源加载，内联对象直接落盘。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    Remote(String),
    Inline {
        label: String,
        origin: Origin,
        data: Vec<u8>,
    },
}

/// 远程索引里的值：指针交给 `target_url`，内联对象直接作为来源。
pub(super) fn remote_target(spec: &Spec, entry: &Entry) -> Result<Target, String> {
    match entry {
        Entry::Pointer(value) => Ok(Target::Remote(target_url(spec, value)?)),
        Entry::Inline(value) => Ok(Target::Inline {
            label: format!("{}#{}", spec.index_url(), spec.key),
            origin: Origin::Url(spec.index_url()),
            data: pretty_line(value)?.into_bytes(),
        }),
    }
}

/// 把索引里的值变成最终要下载的 URL。
///
/// 相对值按仓库根拼；完整 URL 原样返回。目标最后一段是 `byk.tap.json` 时
/// 直接拒绝——索引只路由一跳，不允许套娃。
pub(super) fn target_url(spec: &Spec, value: &str) -> Result<String, String> {
    let value = value.trim();

    if let Some((scheme, _)) = value.split_once("://") {
        if scheme != "http" && scheme != "https" {
            return Err(unsupported_scheme_error(scheme));
        }
        ensure_not_index(value)?;
        return Ok(value.to_string());
    }

    let path = relative_path(value)?;
    let encoded = path
        .iter()
        .map(|segment| source::encode_segment(segment))
        .collect::<Vec<_>>()
        .join("/");
    let url = Forge::Github.raw_url(
        &source::encode_segment(&spec.user),
        &source::encode_segment(&with_prefix(&spec.repo)),
        &source::encode_ref(&spec.reference),
        &encoded,
    );
    ensure_not_index(&url)?;
    Ok(url)
}

fn relative_path(value: &str) -> Result<Vec<String>, String> {
    if value.starts_with('/') || value.starts_with('~') || looks_like_windows_drive(value) {
        return Err(local_path_error(value));
    }
    if value.contains('\\') {
        return Err(trf!(
            "Invalid tap target {:?}: use `/` as the path separator",
            "tap 目标无效：{:?}：请用 `/` 作为路径分隔符",
            value
        ));
    }

    let mut segments = Vec::new();
    for segment in value.split('/') {
        if segment.is_empty() || segment == ".." {
            return Err(trf!(
                "Invalid tap target {:?}: path must stay inside the repository",
                "tap 目标无效：{:?}：路径不能跳出仓库",
                value
            ));
        }
        if segment == "." {
            continue;
        }
        segments.push(segment.to_string());
    }
    if segments.is_empty() {
        return Err(trf!(
            "Invalid tap target {:?}: the path is empty",
            "tap 目标无效：{:?}：路径为空",
            value
        ));
    }
    Ok(segments)
}

fn looks_like_windows_drive(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn local_path_error(value: &str) -> String {
    trf!(
        "Invalid tap target {:?}: must be an http(s) URL or a path relative to the repository root",
        "tap 目标无效：{:?}：必须是 http(s) URL 或相对于仓库根目录的路径",
        value
    )
}

fn ensure_not_index(url: &str) -> Result<(), String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    if last == INDEX_FILE {
        return Err(index_target_error(url));
    }
    Ok(())
}

fn unsupported_scheme_error(scheme: &str) -> String {
    trf!(
        "Unsupported tap target scheme: {}\nHint: only http and https URLs are supported",
        "不支持的 tap 目标协议：{}\n提示：只支持 http 和 https URL",
        scheme
    )
}

fn index_target_error(target: &str) -> String {
    trf!(
        "Tap target must be an alias file, not another tap index: {}\nHint: byk.tap.json only routes one level",
        "tap 目标必须是别名文件，不能是另一个 tap 索引：{}\n提示：byk.tap.json 只路由一层",
        target
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec() -> Spec {
        parse_source("aaa/bb@v1/build").unwrap()
    }

    #[test]
    fn parses_three_part_specs_with_and_without_ref() {
        let parsed = parse_source("aaa/bb/build").unwrap();
        assert_eq!(parsed.user, "aaa");
        assert_eq!(parsed.repo, "bb");
        assert_eq!(parsed.reference, "HEAD");
        assert_eq!(parsed.key, "build");

        assert_eq!(
            parsed.index_url(),
            "https://raw.githubusercontent.com/aaa/byk-bb/HEAD/byk.tap.json"
        );
        assert_eq!(
            spec().index_url(),
            "https://raw.githubusercontent.com/aaa/byk-bb/v1/byk.tap.json"
        );
    }

    #[test]
    fn adds_the_prefix_once_instead_of_stripping_it() {
        // 前缀只加不回读：`aaa/byk-bb` 找的是 GitHub 上的 `aaa/byk-byk-bb`
        let plain = parse_source("aaa/bb/build").unwrap();
        let prefixed = parse_source("aaa/byk-bb/build").unwrap();

        assert_eq!(plain.repo, "bb");
        assert_eq!(prefixed.repo, "byk-bb");
        assert_eq!(
            prefixed.index_url(),
            "https://raw.githubusercontent.com/aaa/byk-byk-bb/HEAD/byk.tap.json"
        );
        assert_ne!(prefixed, plain);
    }

    #[test]
    fn rejects_bad_shapes() {
        for bad in [
            "",
            "aaa",
            "aaa/",
            "aaa/bb",
            "aaa/bb/",
            "aaa//build",
            "aaa/bb/build/more",
            "aaa/bb/.",
            "aaa/bb/..",
            "aaa/bb@/build",
            "aaa/bb@@v1/build",
            ".byk.json",
        ] {
            assert!(parse_source(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_a_bare_key() {
        // 单 key 的本地搜索已移除：走 tap 必须写清仓库
        let err = parse_source("build").unwrap_err();
        assert!(err.contains("<user>/<repo>"), "{err}");
    }

    #[test]
    fn parses_a_slashed_ref_behind_a_hash() {
        let parsed = parse_source("aaa/bb@feature/x#build").unwrap();
        assert_eq!(parsed.reference, "feature/x");
        assert_eq!(parsed.key, "build");
        assert_eq!(
            parsed.index_url(),
            "https://raw.githubusercontent.com/aaa/byk-bb/feature/x/byk.tap.json"
        );

        let parsed = parse_source("aaa/bb#build").unwrap();
        assert_eq!(parsed.reference, "HEAD");
        assert_eq!(parsed.key, "build");
    }

    #[test]
    fn rejects_a_key_left_of_the_hash() {
        for bad in [
            "aaa/bb/build#x",
            "aaa/bb@v1/#build",
            "aaa/bb@feature//x#build",
            "aaa/bb#",
        ] {
            assert!(parse_source(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_reserved_metadata_keys() {
        let err = parse_source("aaa/bb/$schema").unwrap_err();
        assert!(err.contains("reserved for metadata"), "{err}");
    }

    #[test]
    fn rejects_a_host_prefix() {
        let err = parse_source("github.com/aaa/bb/build").unwrap_err();
        assert!(err.contains("must not include a host"), "{err}");
        assert!(err.contains("Did you mean `aaa/bb/build`?"), "{err}");

        // 去掉主机后不足三段，别建议一个同样非法的写法
        let err = parse_source("github.com/aaa/bb").unwrap_err();
        assert!(err.contains("must not include a host"), "{err}");
        assert!(!err.contains("Did you mean"), "{err}");
    }

    #[test]
    fn rejects_components_that_are_not_valid_names() {
        for bad in [
            r"aaa/b\b/build",
            "aaa/b b/build",
            "C:/bb/build",
            "aaa/bb!/build",
        ] {
            let err = parse_source(bad).unwrap_err();
            assert!(err.contains("Invalid GitHub tap"), "{bad}: {err}");
        }
    }

    #[test]
    fn selects_the_requested_entry() {
        let index = br#"{
            "build": "aliases/build.byk.json",
            "$schema": "https://example.com/tap.schema.json"
        }"#;
        assert_eq!(
            select(index, &spec(), "idx").unwrap(),
            Entry::Pointer("aliases/build.byk.json".to_string())
        );
    }

    #[test]
    fn selects_an_inline_object() {
        let index = br#"{"build": {"run": "echo hi"}}"#;

        assert_eq!(
            select(index, &spec(), "idx").unwrap(),
            Entry::Inline(json!({"run": "echo hi"}))
        );
    }

    #[test]
    fn missing_key_lists_sorted_entries_without_metadata() {
        let spec = parse_source("aaa/bb/nope").unwrap();
        let err = select(br#"{"z": "1", "a": "2", "$x": "3"}"#, &spec, "idx").unwrap_err();

        assert!(err.contains("Tap key not found: \"nope\""), "{err}");
        assert!(err.contains("Available: a, z"), "{err}");
        assert!(!err.contains("$x"), "{err}");
    }

    #[test]
    fn missing_key_in_an_empty_index_says_so() {
        let spec = parse_source("aaa/bb/nope").unwrap();
        let err = select(b"{}", &spec, "idx").unwrap_err();
        assert!(err.contains("The index has no entries"), "{err}");
    }

    #[test]
    fn rejects_values_that_are_not_usable_strings_or_objects() {
        for bad in ["1", "true", "null", "[]"] {
            let index = format!(r#"{{"build": {bad}}}"#);
            let err = select(index.as_bytes(), &spec(), "idx").unwrap_err();
            assert!(err.contains("must be a string or an object"), "{err}");
        }

        let err = select(br#"{"build": "  "}"#, &spec(), "idx").unwrap_err();
        assert!(err.contains("is empty"), "{err}");
    }

    #[test]
    fn rejects_invalid_index_documents() {
        let err = select(b"{not json", &spec(), "idx").unwrap_err();
        assert!(err.starts_with("Failed to parse tap index idx:"), "{err}");

        let err = select(b"[]", &spec(), "idx").unwrap_err();
        assert!(err.contains("must be a JSON object"), "{err}");
    }

    #[test]
    fn resolves_relative_targets_from_the_repository_root() {
        let spec = spec();
        let want = "https://raw.githubusercontent.com/aaa/byk-bb/v1/aliases/build.byk.json";

        assert_eq!(target_url(&spec, "aliases/build.byk.json").unwrap(), want);
        assert_eq!(target_url(&spec, "./aliases/build.byk.json").unwrap(), want);
        assert_eq!(
            target_url(&spec, "dir name/中文.byk.json").unwrap(),
            "https://raw.githubusercontent.com/aaa/byk-bb/v1/dir%20name/%E4%B8%AD%E6%96%87.byk.json"
        );
    }

    #[test]
    fn keeps_absolute_urls_untouched() {
        assert_eq!(
            target_url(&spec(), "https://example.com/x/tool.byk.json").unwrap(),
            "https://example.com/x/tool.byk.json"
        );
    }

    #[test]
    fn rejects_local_paths_and_escaping_segments() {
        for bad in [
            "/abs/x.byk.json",
            "~/x.byk.json",
            "C:/x.byk.json",
            "../x.byk.json",
            "a/../x.byk.json",
            "a//x.byk.json",
            "a/",
            ".",
            "a\\b.byk.json",
        ] {
            assert!(target_url(&spec(), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_unsupported_url_schemes() {
        let err = target_url(&spec(), "ftp://example.com/x.byk.json").unwrap_err();
        assert!(err.contains("Unsupported tap target scheme: ftp"), "{err}");
    }

    #[test]
    fn refuses_a_target_that_is_another_index() {
        for bad in [
            "byk.tap.json",
            "nested/byk.tap.json",
            "https://example.com/byk.tap.json",
            "https://example.com/byk.tap.json?x=1",
        ] {
            let err = target_url(&spec(), bad).unwrap_err();
            assert!(err.contains("not another tap index"), "{bad}: {err}");
        }
    }
}
