//! 原始 JSON → 结构化别名数据的转换：文件名校验、优先级解析、key 过滤、值类型转换。

use crate::model::AliasValue;
use crate::model::{Domains, Scope};

/// 文件名 stem 是否合法：空串（匿名文件）或仅含字母、数字、`-`、`_`、中文。
pub(crate) fn validate_filename(stem: &str) -> bool {
    if stem.is_empty() {
        return true;
    }
    if stem.contains('.') {
        return false;
    }
    stem.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || is_cjk_ideograph(c))
}

/// CJK 表意文字的 Unicode 区块：扩展 A–I、基本区与兼容区。
///
/// 按区块整段接受，不区分区块内尚未分配的码位。
const CJK_IDEOGRAPH_RANGES: &[(u32, u32)] = &[
    (0x3400, 0x4DBF),   // Extension A
    (0x4E00, 0x9FFF),   // Unified Ideographs
    (0xF900, 0xFAFF),   // Compatibility Ideographs
    (0x20000, 0x2A6DF), // Extension B
    (0x2A700, 0x2B73F), // Extension C
    (0x2B740, 0x2B81F), // Extension D
    (0x2B820, 0x2CEAF), // Extension E
    (0x2CEB0, 0x2EBEF), // Extension F
    (0x2EBF0, 0x2EE5F), // Extension I
    (0x2F800, 0x2FA1F), // Compatibility Ideographs Supplement
    (0x30000, 0x3134F), // Extension G
    (0x31350, 0x323AF), // Extension H
];

fn is_cjk_ideograph(c: char) -> bool {
    let code = c as u32;
    CJK_IDEOGRAPH_RANGES
        .iter()
        .any(|&(low, high)| (low..=high).contains(&code))
}

/// 文件进入合并空间时的默认优先级：`work` 高于命名域，进目录即可裸调用。
fn default_priority(scope: &Scope, domains: &Domains) -> i32 {
    domains.priority(scope)
}

/// 解析 `$priority`；返回当前域的值与需要报告的告警。
///
/// - 数字：所有域同值
/// - 对象：按域名取，缺键取该域的默认值
///
/// 对象里的每个合法键都会校验，当前域用不到的键写错也能被 `--check` 发现。
pub(crate) fn parse_priority(
    raw: &serde_json::Value,
    scope: &Scope,
    domains: &Domains,
) -> (i32, Vec<String>) {
    match raw {
        serde_json::Value::Number(number) => match priority_number(number) {
            Some(value) => (value, Vec::new()),
            None => (
                default_priority(scope, domains),
                vec![
                    "$priority is out of range for a 32-bit integer; using the default".to_string(),
                ],
            ),
        },
        serde_json::Value::Object(object) => parse_priority_object(object, scope, domains),
        _ => (
            default_priority(scope, domains),
            vec![format!(
                "$priority must be a number or an object with {}; using the default",
                priority_keys()
                    .iter()
                    .map(|key| format!("\"{}\"", key))
                    .collect::<Vec<_>>()
                    .join(" / ")
            )],
        ),
    }
}

fn parse_priority_object(
    object: &serde_json::Map<String, serde_json::Value>,
    scope: &Scope,
    domains: &Domains,
) -> (i32, Vec<String>) {
    let mut warnings = Vec::new();
    // 两档：`work` 是当前目录身份，`other` 是其余所有文件域。`other` 描述的是关系
    // 而不是成员资格——配置不需要知道有哪些域，加域不用改 `$priority`。
    // 缺键时落回「这个域自己的默认优先级」，所以每个域的兜底可以不一样。
    let mut work = domains.priority(&Scope::Work);
    let mut other = domains.priority(scope);

    for (key, raw) in object {
        let slot = match key.as_str() {
            "work" => &mut work,
            "other" => &mut other,
            _ => {
                warnings.push(format!(
                    "$priority has unknown field {:?}; expected {}",
                    key,
                    quoted_keys(&priority_keys())
                ));
                continue;
            }
        };
        match raw {
            serde_json::Value::Number(number) => match priority_number(number) {
                Some(value) => *slot = value,
                None => warnings.push(format!(
                    "$priority.{key} is out of range for a 32-bit integer; using the default"
                )),
            },
            _ => warnings.push(format!(
                "$priority.{key} must be a number; using the default"
            )),
        }
    }

    let value = match scope {
        Scope::Work => work,
        Scope::Named(_) => other,
        // 特殊文件不是别名文件，不会走到优先级解析
        Scope::Special => domains.priority(scope),
    };
    (value, warnings)
}

/// `$priority` 对象认识的键：`work` 与其余文件域那一档。
fn priority_keys() -> [&'static str; 2] {
    ["work", "other"]
}

fn quoted_keys(keys: &[&str]) -> String {
    match keys {
        [only] => format!("\"{}\"", only),
        [first, second] => format!("\"{}\" or \"{}\"", first, second),
        _ => {
            let (last, rest) = keys.split_last().expect("at least one key");
            let mut text = rest
                .iter()
                .map(|key| format!("\"{}\"", key))
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!(", or \"{}\"", last));
            text
        }
    }
}

/// 一个 JSON 数字 → i32 优先级；小数先向下取整，超出 i32 返回 `None`。
///
/// 不用 `as i32`：整数分支会截断，浮点分支会饱和，两者都会静默改值。
fn priority_number(number: &serde_json::Number) -> Option<i32> {
    if let Some(value) = number.as_i64() {
        return i32::try_from(value).ok();
    }
    if let Some(value) = number.as_u64() {
        return i32::try_from(value).ok();
    }

    let floored = number.as_f64()?.floor();
    if floored < i32::MIN as f64 || floored > i32::MAX as f64 {
        return None;
    }
    Some(floored as i32)
}

/// 宽容布尔：布尔为准，`"true"` / `1` 之类也认，其余回落到调用方给的默认值。
///
/// 与 `$recursive` 同一套规则——写错不该让别名从合并空间里莫名消失
/// 或莫名出现，布尔语义以最直观的写法为准。
fn parse_bool(raw: &serde_json::Value, default: bool) -> bool {
    match raw {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        _ => default,
    }
}

/// 解析 `$private`：默认 `false`（可见）。
pub(crate) fn parse_private(raw: &serde_json::Value) -> bool {
    parse_bool(raw, false)
}

/// 解析 `$clone`：默认 `true`（可被复制）——没写或写错都保持最直观的行为。
pub(crate) fn parse_clone(raw: &serde_json::Value) -> bool {
    parse_bool(raw, true)
}

fn is_valid_bool(raw: &serde_json::Value) -> bool {
    match raw {
        serde_json::Value::Bool(_) => true,
        serde_json::Value::Number(n) => n.as_f64().is_some(),
        serde_json::Value::String(s) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "1" | "0" | "true" | "false" | "yes" | "no" | "on" | "off"
        ),
        _ => false,
    }
}

/// `$private` 是否是合法写法；非法值按 `false` 处理，由调用方负责告警。
pub(crate) fn is_valid_private(raw: &serde_json::Value) -> bool {
    is_valid_bool(raw)
}

/// `$clone` 是否是合法写法；非法值按 `true` 处理，由调用方负责告警。
pub(crate) fn is_valid_clone(raw: &serde_json::Value) -> bool {
    is_valid_bool(raw)
}

/// 解析 `$paths` 数组，过滤非字符串条目。
///
/// 返回 `None` 表示「没有声明或类型不对」——调用方应继续沿用继承值；
/// 返回 `Some(vec![])` 表示显式声明了空数组，必须覆盖继承值。
/// 这个区分是 `$paths: []` 能清空父级路径的关键。
pub(crate) fn parse_paths(raw: &serde_json::Value) -> Option<Vec<String>> {
    let items = raw.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| item.as_str().map(String::from))
            .collect(),
    )
}

/// 递归过滤：丢掉 key 含 `@`/`.`/空格 的条目与非法的值类型。
///
/// 含 `$cmd` 且无非 `$` 子键的 object 是别名叶子，整体保留；含 `$cmd` 又有普通子键的
/// 违反叶子互斥，忽略 `$cmd`、作为分组继续递归；其余 object 视为分组继续递归。
/// array / number / bool / null 静默丢弃。
pub(crate) fn filter_invalid_keys(
    data: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    let mut result = serde_json::Map::new();
    for (key, val) in data {
        if key.contains('@') || key.contains('.') || key.contains(' ') {
            continue;
        }
        match val {
            serde_json::Value::Object(inner) => {
                // 叶子互斥：既有 $cmd 又有普通子键 → 忽略 $cmd，按分组处理。
                if is_meta_object(inner) && !is_meta_only(inner) {
                    let mut group = inner.clone();
                    group.remove("$cmd");
                    let filtered = filter_invalid_keys(&group);
                    if !filtered.is_empty() {
                        result.insert(key.clone(), serde_json::Value::Object(filtered));
                    }
                } else if is_meta_object(inner) {
                    result.insert(key.clone(), val.clone());
                } else {
                    let filtered = filter_invalid_keys(inner);
                    if !filtered.is_empty() {
                        result.insert(key.clone(), serde_json::Value::Object(filtered));
                    }
                }
            }
            serde_json::Value::String(_) | serde_json::Value::Bool(_) => {
                result.insert(key.clone(), val.clone());
            }
            // 分组对象的 `$paths` 是数组，但必须留到合并阶段做逐层继承；
            // 别名对象走 is_meta_object 整体保留，不受这里影响。
            serde_json::Value::Array(_) if key == "$paths" => {
                result.insert(key.clone(), val.clone());
            }
            _ => {} // 其他类型（Number, Array, Null）静默丢弃
        }
    }
    result
}

/// object 是否含 `$cmd`（叶子节点）；只有 `$cwd`/`$mode` 的是分组。
pub(crate) fn is_meta_object(object: &serde_json::Map<String, serde_json::Value>) -> bool {
    object.contains_key("$cmd")
}

/// 对象是否只包含 `$` 元数据（别名树中的空分组）。
pub(crate) fn is_meta_only(object: &serde_json::Map<String, serde_json::Value>) -> bool {
    object.keys().all(|key| key.starts_with('$'))
}

/// string 或含 `$` 前缀 key 的 object 都是叶子。
pub(crate) fn is_alias_value(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::String(_) => true,
        serde_json::Value::Object(obj) => is_meta_object(obj),
        _ => false,
    }
}

pub(crate) fn to_alias_value(val: &serde_json::Value) -> Option<AliasValue> {
    match val {
        serde_json::Value::String(s) => Some(AliasValue::Str(s.clone())),
        serde_json::Value::Object(_) => serde_json::from_value(val.clone()).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DEFAULT_DOMAIN;
    use crate::model::Mode;
    use crate::model::to_alias_definition;
    use serde_json::json;
    use std::path::PathBuf;

    fn domains() -> Domains {
        Domains::with_default(DEFAULT_DOMAIN, PathBuf::from("/tmp/alias"))
    }

    fn work() -> Scope {
        Scope::Work
    }

    fn alias() -> Scope {
        Scope::Named(DEFAULT_DOMAIN.to_string())
    }

    fn parse(raw: &serde_json::Value, scope: &Scope) -> (i32, Vec<String>) {
        parse_priority(raw, scope, &domains())
    }

    #[test]
    fn validate_empty_stem() {
        assert!(validate_filename(""));
    }

    #[test]
    fn validate_ascii_alphanumeric() {
        assert!(validate_filename("release"));
        assert!(validate_filename("build123"));
    }

    #[test]
    fn validate_with_hyphen() {
        assert!(validate_filename("my-alias"));
    }

    #[test]
    fn validate_with_underscore() {
        assert!(validate_filename("my_alias"));
    }

    #[test]
    fn validate_cjk_chars() {
        assert!(validate_filename("部署"));
        assert!(validate_filename("测试文件"));
        assert!(validate_filename("㐀")); // Extension A
        assert!(validate_filename("𠀀")); // Extension B, non-BMP
    }

    #[test]
    fn validate_rejects_dot() {
        assert!(!validate_filename("file.name"));
        assert!(!validate_filename("a.b"));
    }

    #[test]
    fn validate_rejects_at() {
        assert!(!validate_filename("@release"));
    }

    #[test]
    fn validate_rejects_special_chars() {
        assert!(!validate_filename("hello!"));
        assert!(!validate_filename("path/to"));
        assert!(!validate_filename("name space"));
    }

    #[test]
    fn cjk_ideograph_in_range() {
        assert!(is_cjk_ideograph('中')); // U+4E2D
        assert!(is_cjk_ideograph('文')); // U+6587
        assert!(is_cjk_ideograph('\u{3400}')); // Extension A 起点
        assert!(is_cjk_ideograph('\u{20000}')); // Extension B 起点
        assert!(is_cjk_ideograph('\u{2F800}')); // Compatibility Supplement 起点
    }

    #[test]
    fn cjk_ideograph_boundary() {
        assert!(is_cjk_ideograph('\u{4e00}')); // 基本区起点
        assert!(is_cjk_ideograph('\u{9fff}')); // 基本区终点
        assert!(is_cjk_ideograph('\u{323af}')); // Extension H 终点
    }

    #[test]
    fn cjk_ideograph_out_of_range() {
        assert!(!is_cjk_ideograph('a'));
        assert!(!is_cjk_ideograph('1'));
        assert!(!is_cjk_ideograph('-'));
        assert!(!is_cjk_ideograph('\u{33ff}')); // Extension A 之前
        assert!(!is_cjk_ideograph('あ')); // 假名不是表意文字
        assert!(!is_cjk_ideograph('🙂'));
        assert!(!is_cjk_ideograph('\u{323b0}')); // Extension H 之后
    }

    #[test]
    fn priority_integer_keeps_negatives() {
        assert_eq!(parse(&json!(42), &work()).0, 42);
        assert_eq!(parse(&json!(-5), &work()).0, -5);
        assert!(parse(&json!(42), &work()).1.is_empty());
    }

    #[test]
    fn priority_float_floors() {
        assert_eq!(parse(&json!(3.7), &work()).0, 3);
        assert_eq!(parse(&json!(-2.5), &work()).0, -3);
        assert_eq!(parse(&json!(-0.5), &work()).0, -1);
    }

    #[test]
    fn priority_out_of_range_falls_back_with_a_warning() {
        for value in [
            json!(2147483648i64),
            json!(-2147483649i64),
            json!(4294967296i64),
            json!(9223372036854775807i64),
            json!(1e30),
        ] {
            let (priority, warnings) = parse(&value, &work());
            assert_eq!(priority, 1, "{value}");
            assert_eq!(warnings.len(), 1, "{value}");
            assert!(warnings[0].contains("out of range"), "{warnings:?}");
        }
    }

    #[test]
    fn priority_object_uses_the_current_identity() {
        let raw = json!({"work": -1, "other": 5});

        assert_eq!(parse(&raw, &work()).0, -1);
        assert_eq!(parse(&raw, &alias()).0, 5);
        assert!(parse(&raw, &work()).1.is_empty());
    }

    #[test]
    fn priority_other_key_covers_every_named_domain() {
        let raw = json!({"work": -1, "other": 5});

        // `other` 不是某个域的名字，是其余所有文件域共用的那一档
        let (priority, warnings) = parse(&raw, &Scope::Named("proj".into()));

        assert_eq!(priority, 5);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn priority_object_missing_key_uses_the_default() {
        let raw = json!({"work": -1});

        assert_eq!(parse(&raw, &work()).0, -1);
        assert_eq!(parse(&raw, &alias()).0, 0);
    }

    #[test]
    fn priority_object_validates_both_identities() {
        let raw = json!({"work": "low", "other": 2147483648i64});

        let (priority, warnings) = parse(&raw, &work());

        assert_eq!(priority, 1);
        assert_eq!(warnings.len(), 2);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("$priority.work must be a number")),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("$priority.other is out of range")),
            "{warnings:?}"
        );
    }

    #[test]
    fn priority_object_warns_about_unknown_keys() {
        let (priority, warnings) = parse(&json!({"w": -1}), &work());

        assert_eq!(priority, 1);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("unknown field \"w\""), "{warnings:?}");
    }

    #[test]
    fn private_accepts_truthy_shapes() {
        assert!(parse_private(&json!(true)));
        assert!(parse_private(&json!(1)));
        assert!(parse_private(&json!("true")));
        assert!(parse_private(&json!("YES")));
        assert!(!parse_private(&json!(false)));
        assert!(!parse_private(&json!(0)));
        assert!(!parse_private(&json!("no")));
        assert!(!parse_private(&json!(null)));
    }

    #[test]
    fn private_validity_rejects_typos() {
        assert!(is_valid_private(&json!(true)));
        assert!(is_valid_private(&json!(0)));
        assert!(is_valid_private(&json!("false")));
        assert!(is_valid_private(&json!("OFF")));
        assert!(!is_valid_private(&json!("ture")));
        assert!(!is_valid_private(&json!(null)));
        assert!(!is_valid_private(&json!({})));
        assert!(!is_valid_private(&json!([])));
    }

    #[test]
    fn clone_defaults_to_true_and_rejects_typos() {
        assert!(parse_clone(&json!(true)));
        assert!(parse_clone(&json!("yes")));
        assert!(!parse_clone(&json!(false)));
        assert!(!parse_clone(&json!("off")));
        // 写错或没写都保持“可复制”，不能把内容意外锁死
        assert!(parse_clone(&json!(null)));
        assert!(parse_clone(&json!("ture")));

        assert!(is_valid_clone(&json!(true)));
        assert!(is_valid_clone(&json!("false")));
        assert!(!is_valid_clone(&json!("ture")));
        assert!(!is_valid_clone(&json!(null)));
    }

    #[test]
    fn priority_non_number_fallback() {
        for value in [json!("high"), json!(true), json!(null), json!([])] {
            let (priority, warnings) = parse(&value, &work());
            assert_eq!(priority, 1, "{value}");
            assert_eq!(warnings.len(), 1, "{value}");
        }
        assert_eq!(parse(&json!("high"), &alias()).0, 0);
    }

    #[test]
    fn is_meta_object_true() {
        let obj = json!({"$cmd": "echo hello"}).as_object().unwrap().clone();
        assert!(is_meta_object(&obj));
    }

    #[test]
    fn is_meta_object_false() {
        let obj = json!({"name": "test"}).as_object().unwrap().clone();
        assert!(!is_meta_object(&obj));
    }

    #[test]
    fn is_meta_object_empty() {
        let obj = serde_json::Map::new();
        assert!(!is_meta_object(&obj));
    }

    #[test]
    fn filter_empty_object() {
        let input = serde_json::Map::new();
        assert!(filter_invalid_keys(&input).is_empty());
    }

    #[test]
    fn filter_rejects_at_in_key() {
        let data = json!({"k@ey": "val", "ok": "yes"})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert!(result.contains_key("ok"));
    }

    #[test]
    fn filter_rejects_dot_in_key() {
        let data = json!({"k.ey": "val", "ok": "yes"})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert!(result.contains_key("ok"));
    }

    #[test]
    fn filter_rejects_space_in_key() {
        let data = json!({"ke y": "val", "ok": "yes"})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert!(result.contains_key("ok"));
    }

    #[test]
    fn filter_keeps_string_value() {
        let data = json!({"cmd": "echo hello"}).as_object().unwrap().clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert_eq!(result["cmd"], json!("echo hello"));
    }

    #[test]
    fn filter_keeps_bool_value() {
        let data = json!({"flag": true}).as_object().unwrap().clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert_eq!(result["flag"], json!(true));
    }

    #[test]
    fn filter_drops_number() {
        let data = json!({"count": 42}).as_object().unwrap().clone();
        assert!(filter_invalid_keys(&data).is_empty());
    }

    #[test]
    fn filter_drops_null() {
        let data = json!({"n": null}).as_object().unwrap().clone();
        assert!(filter_invalid_keys(&data).is_empty());
    }

    #[test]
    fn filter_drops_array() {
        let data = json!({"items": [1, 2]}).as_object().unwrap().clone();
        assert!(filter_invalid_keys(&data).is_empty());
    }

    #[test]
    fn filter_preserves_meta_object() {
        let data = json!({"deploy": {"$cmd": "deploy.sh", "$cwd": "/app"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert!(result["deploy"].as_object().unwrap().contains_key("$cmd"));
    }

    #[test]
    fn filter_leaf_mutual_exclusion_drops_cmd_keeps_children() {
        // 既有 $cmd 又有普通子键 → 忽略 $cmd，保留子节点作为分组。
        let data = json!({
            "deploy": {
                "$cmd": "echo default",
                "$cwd": "/app",
                "prod": "echo prod",
                "dev": "echo dev"
            }
        })
        .as_object()
        .unwrap()
        .clone();
        let result = filter_invalid_keys(&data);
        let deploy = result["deploy"].as_object().unwrap();
        assert!(!deploy.contains_key("$cmd"));
        assert_eq!(deploy["$cwd"], json!("/app"));
        assert_eq!(deploy["prod"], json!("echo prod"));
        assert_eq!(deploy["dev"], json!("echo dev"));
    }

    #[test]
    fn filter_recurses_nested_object() {
        let data = json!({"group": {"inner": "value"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        let group = result["group"].as_object().unwrap();
        assert_eq!(group["inner"], json!("value"));
    }

    #[test]
    fn filter_drops_empty_nested_after_filtering() {
        // 嵌套对象中所有值都被过滤掉 → 整个节点消失
        let data = json!({"group": {"count": 42}}).as_object().unwrap().clone();
        assert!(filter_invalid_keys(&data).is_empty());
    }

    #[test]
    fn alias_value_string() {
        assert!(is_alias_value(&json!("echo hello")));
    }

    #[test]
    fn alias_value_meta_object() {
        assert!(is_alias_value(&json!({"$cmd": "build.sh"})));
    }

    #[test]
    fn alias_value_plain_object_is_not_leaf() {
        assert!(!is_alias_value(&json!({"name": "test"})));
    }

    #[test]
    fn alias_value_number_is_not_leaf() {
        assert!(!is_alias_value(&json!(42)));
    }

    #[test]
    fn alias_value_null_is_not_leaf() {
        assert!(!is_alias_value(&json!(null)));
    }

    #[test]
    fn to_alias_from_string() {
        let result = to_alias_value(&json!("echo hi"));
        assert!(matches!(result, Some(AliasValue::Str(s)) if s == "echo hi"));
    }

    #[test]
    fn to_alias_from_meta() {
        let result = to_alias_value(&json!({"$cmd": "npm run build", "$cwd": "/proj"}));
        match result {
            Some(AliasValue::Meta { cmd, cwd, .. }) => {
                assert_eq!(cmd, "npm run build");
                assert_eq!(cwd, Some("/proj".into()));
            }
            _ => panic!("Expected Meta"),
        }
    }

    #[test]
    fn to_alias_from_invalid() {
        assert!(to_alias_value(&json!(42)).is_none());
        assert!(to_alias_value(&json!(null)).is_none());
    }

    #[test]
    fn to_alias_recursive_true() {
        let result = to_alias_value(&json!({"$cmd": "byk build", "$recursive": true}));
        assert!(matches!(
            result,
            Some(AliasValue::Meta {
                recursive: Some(true),
                ..
            })
        ));
    }

    #[test]
    fn to_alias_recursive_absent_is_none() {
        let result = to_alias_value(&json!({"$cmd": "byk build"}));
        assert!(matches!(
            result,
            Some(AliasValue::Meta {
                recursive: None,
                ..
            })
        ));
    }

    #[test]
    fn to_alias_recursive_string_value_is_coerced() {
        // 写成字符串也不该让整条别名消失
        let result = to_alias_value(&json!({"$cmd": "byk build", "$recursive": "true"}));
        assert!(matches!(
            result,
            Some(AliasValue::Meta {
                recursive: Some(true),
                ..
            })
        ));
    }

    #[test]
    fn to_alias_recursive_weird_value_keeps_alias() {
        // 类型写错按「不放行」处理，但别名本身要留下来
        let result = to_alias_value(&json!({"$cmd": "byk build", "$recursive": []}));
        assert!(matches!(
            result,
            Some(AliasValue::Meta {
                recursive: Some(false),
                ..
            })
        ));
    }

    #[test]
    fn definition_from_meta_recursive() {
        let av = to_alias_value(&json!({"$cmd": "byk build", "$recursive": true})).unwrap();
        assert!(to_alias_definition(&av).recursive);
    }

    #[test]
    fn definition_from_str() {
        let av = AliasValue::Str("echo hello".into());
        let def = to_alias_definition(&av);
        assert_eq!(def.command, "echo hello");
        assert_eq!(def.cwd, None);
    }

    #[test]
    fn definition_from_meta() {
        let av = AliasValue::Meta {
            cmd: "build".into(),
            cwd: Some("/app".into()),
            mode: Some(Mode::Interactive),
            description: None,
            recursive: None,
        };
        let def = to_alias_definition(&av);
        assert_eq!(def.command, "build");
        assert_eq!(def.cwd, Some("/app".into()));
        assert_eq!(def.mode, Mode::Interactive);
        assert!(!def.recursive);
    }

    #[test]
    fn definition_from_meta_defaults() {
        let av = AliasValue::Meta {
            cmd: "run".into(),
            cwd: None,
            mode: None,
            description: None,
            recursive: None,
        };
        let def = to_alias_definition(&av);
        assert_eq!(def.mode, Mode::Normal);
        assert_eq!(def.cwd, None);
        assert!(!def.recursive);
    }

    #[test]
    fn definition_from_str_is_normal() {
        let av = AliasValue::Str("echo hi".into());
        assert_eq!(to_alias_definition(&av).mode, Mode::Normal);
    }

    #[test]
    fn parse_paths_keeps_string_entries() {
        assert_eq!(
            parse_paths(&json!(["./bin", "~/tools/bin"])),
            Some(vec!["./bin".to_string(), "~/tools/bin".to_string()])
        );
    }

    #[test]
    fn parse_paths_empty_array_is_explicit_empty() {
        // 空数组是有效声明，必须和「没写」区分开
        assert_eq!(parse_paths(&json!([])), Some(Vec::new()));
    }

    #[test]
    fn parse_paths_filters_non_string_entries() {
        assert_eq!(
            parse_paths(&json!(["./bin", 42, null])),
            Some(vec!["./bin".to_string()])
        );
    }

    #[test]
    fn parse_paths_non_array_is_none() {
        assert_eq!(parse_paths(&json!("nope")), None);
        assert_eq!(parse_paths(&json!(42)), None);
        assert_eq!(parse_paths(&json!(null)), None);
        assert_eq!(parse_paths(&json!({})), None);
    }

    #[test]
    fn filter_keeps_group_paths_array() {
        let data = json!({"group": {"$paths": ["./bin"], "hi": "echo hi"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        let group = result["group"].as_object().unwrap();
        assert_eq!(group["$paths"], json!(["./bin"]));
    }

    #[test]
    fn filter_drops_other_arrays_in_groups() {
        let data = json!({"group": {"$custom": [1], "hi": "echo hi"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        let group = result["group"].as_object().unwrap();
        assert!(!group.contains_key("$custom"));
    }
}
