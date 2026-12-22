//! 原始 JSON → 结构化别名数据的转换：文件名校验、优先级解析、key 过滤、值类型转换。

use crate::model::{AliasValue, CommandMode};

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

/// 宽容布尔：布尔为准，`"true"` / `1` 之类也认，其余回落到调用方给的默认值。
///
/// 与 `--recursive` 同一套规则——写错不该让别名从合并空间里莫名消失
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

/// 解析 `--private`：默认 `false`（可见）。
pub(crate) fn parse_private(raw: &serde_json::Value) -> bool {
    parse_bool(raw, false)
}

/// 解析 `--clone`：默认 `true`（可被复制）——没写或写错都保持最直观的行为。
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

/// `--private` 是否是合法写法；非法值按 `false` 处理，由调用方负责告警。
pub(crate) fn is_valid_private(raw: &serde_json::Value) -> bool {
    is_valid_bool(raw)
}

/// `--clone` 是否是合法写法；非法值按 `true` 处理，由调用方负责告警。
pub(crate) fn is_valid_clone(raw: &serde_json::Value) -> bool {
    is_valid_bool(raw)
}

/// 解析 `--paths` 数组，过滤非字符串条目。
///
/// 返回 `None` 表示「没有声明或类型不对」——调用方应继续沿用继承值；
/// 返回 `Some(vec![])` 表示显式声明了空数组，必须覆盖继承值。
/// 这个区分是 `--paths: []` 能清空父级路径的关键。
pub(crate) fn parse_paths(raw: &serde_json::Value) -> Option<Vec<String>> {
    let items = raw.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| item.as_str().map(String::from))
            .collect(),
    )
}

/// 递归过滤：丢掉含 `@`/`.`/空格 的条目与非法的值类型；`--` 字段保留，供合并阶段识别。
///
/// 含 `--cmd` 且无普通子键的 object 是别名叶子，整体保留；含 `--cmd` 又有普通子键的
/// 违反叶子互斥，忽略 `--cmd`、作为分组继续递归；其余 object 视为分组继续递归。
/// array / number / bool / null 静默丢弃。
pub(crate) fn filter_invalid_keys(
    data: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    filter_invalid_keys_at(data, true)
}

fn filter_invalid_keys_at(
    data: &serde_json::Map<String, serde_json::Value>,
    is_root: bool,
) -> serde_json::Map<String, serde_json::Value> {
    let mut result = serde_json::Map::new();
    for (key, val) in data {
        if (is_root && key == "$schema")
            || key.contains('@')
            || key.contains('.')
            || key.contains(' ')
        {
            continue;
        }
        match val {
            serde_json::Value::Object(inner) => {
                // 叶子互斥：既有 --cmd 又有普通子键 → 忽略 --cmd，按分组处理。
                if is_meta_object(inner) && !is_meta_only(inner) {
                    let mut group = inner.clone();
                    group.remove("--cmd");
                    let filtered = filter_invalid_keys_at(&group, false);
                    if !filtered.is_empty() {
                        result.insert(key.clone(), serde_json::Value::Object(filtered));
                    }
                } else if is_meta_object(inner) {
                    result.insert(key.clone(), val.clone());
                } else {
                    let filtered = filter_invalid_keys_at(inner, false);
                    if !filtered.is_empty() {
                        result.insert(key.clone(), serde_json::Value::Object(filtered));
                    }
                }
            }
            serde_json::Value::String(_) | serde_json::Value::Bool(_) => {
                result.insert(key.clone(), val.clone());
            }
            // 分组对象的 `--paths` 是数组，但必须留到合并阶段做逐层继承；
            // 别名对象走 is_meta_object 整体保留，不受这里影响。
            serde_json::Value::Array(_) if key == "--paths" => {
                result.insert(key.clone(), val.clone());
            }
            // 直接执行 / 顺序执行数组保持原样，留给 to_alias_value 解析
            serde_json::Value::Array(_) if is_command_array(val) => {
                result.insert(key.clone(), val.clone());
            }
            _ => {} // 其他类型（Number, Array, Null）静默丢弃
        }
    }
    result
}

pub(crate) fn is_metadata_key(key: &str) -> bool {
    matches!(
        key,
        "--cmd"
            | "--cwd"
            | "--mode"
            | "--desc"
            | "--paths"
            | "--private"
            | "--clone"
            | "--recursive"
            | "--var"
    )
}

/// object 是否含 `--cmd`（叶子节点）；只有 `--cwd`/`--mode` 的是分组。
pub(crate) fn is_meta_object(object: &serde_json::Map<String, serde_json::Value>) -> bool {
    object.contains_key("--cmd")
}

/// 对象是否只包含保留元数据（别名树中的空分组）。
pub(crate) fn is_meta_only(object: &serde_json::Map<String, serde_json::Value>) -> bool {
    object.keys().all(|key| is_metadata_key(key))
}

/// shell 拼接数组的片段：全字符串数组（默认编号 0），或 `[0, strings...]`。
fn shell_command_fragments(raw: &serde_json::Value) -> Option<&[serde_json::Value]> {
    let items = raw.as_array()?;
    let rest = match items.first()?.as_i64() {
        Some(CommandMode::JOIN_TAG) => &items[1..],
        Some(_) => return None,
        None => &items[..],
    };
    if rest.is_empty() || rest.iter().any(|item| !item.is_string()) {
        return None;
    }
    Some(rest)
}

/// 直接执行数组：`[1, program, args...]`，去掉编号后的 argv。
pub(crate) fn exec_command_argv(raw: &serde_json::Value) -> Option<Vec<String>> {
    let items = raw.as_array()?;
    let mut iter = items.iter();
    if iter.next()?.as_i64() != Some(CommandMode::EXEC_TAG) {
        return None;
    }
    let argv: Vec<String> = iter
        .map(|item| item.as_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    if argv.first().is_none_or(String::is_empty) {
        return None;
    }
    Some(argv)
}

/// 带顺序路径编号的数组：`[tag, alias.path, ...]`，去掉编号后的别名路径。
fn sequence_paths_with_tag(raw: &serde_json::Value, tag: i64) -> Option<Vec<String>> {
    let items = raw.as_array()?;
    let mut iter = items.iter();
    if iter.next()?.as_i64() != Some(tag) {
        return None;
    }
    let paths: Vec<String> = iter
        .map(|item| item.as_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    if paths.is_empty() || paths.iter().any(String::is_empty) {
        return None;
    }
    Some(paths)
}

/// 顺序执行数组：`[2, alias.path, ...]`，路径从文件根开始。
pub(crate) fn sequence_command_paths(raw: &serde_json::Value) -> Option<Vec<String>> {
    sequence_paths_with_tag(raw, CommandMode::SEQUENCE_TAG)
}

/// 相对顺序执行数组：`[3, alias.path, ...]`，路径以当前别名所在分组为基准。
pub(crate) fn relative_sequence_paths(raw: &serde_json::Value) -> Option<Vec<String>> {
    sequence_paths_with_tag(raw, CommandMode::RELATIVE_SEQUENCE_TAG)
}

/// 数组形式的命令：shell 拼接（默认或编号 0）、编号 1 直接执行、编号 2 顺序执行或编号 3 相对顺序执行。
pub(crate) fn is_command_array(raw: &serde_json::Value) -> bool {
    shell_command_fragments(raw).is_some()
        || exec_command_argv(raw).is_some()
        || sequence_command_paths(raw).is_some()
        || relative_sequence_paths(raw).is_some()
}

/// 数组形式的命令按一个空格拼成单串；空数组或含非字符串元素时返回 `None`。
///
/// 等价于 `items.join(" ")`：只有拼接处补空格，不裁剪元素。
pub(crate) fn join_command_array(raw: &serde_json::Value) -> Option<String> {
    let items = shell_command_fragments(raw)?;
    let mut out = String::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(item.as_str()?);
    }
    Some(out)
}

/// 把别名树里的合法命令数组原地归一为字符串。
///
/// 只处理别名叶子位置与别名对象的 `--cmd`；非法数组保持原样，留给过滤阶段丢弃。
pub(crate) fn normalize_command_arrays(object: &mut serde_json::Map<String, serde_json::Value>) {
    for (key, value) in object.iter_mut() {
        if is_metadata_key(key) {
            continue;
        }
        match value {
            serde_json::Value::Array(_) => {
                if let Some(joined) = join_command_array(value) {
                    *value = serde_json::Value::String(joined);
                }
            }
            serde_json::Value::Object(inner) => {
                if let Some(cmd) = inner.get("--cmd").cloned()
                    && let Some(joined) = join_command_array(&cmd)
                {
                    inner.insert("--cmd".to_string(), serde_json::Value::String(joined));
                }
                normalize_command_arrays(inner);
            }
            _ => {}
        }
    }
}

/// string、合法命令数组，或含 `--cmd` 元数据的 object 都是叶子。
pub(crate) fn is_alias_value(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::String(_) => true,
        serde_json::Value::Array(_) => is_command_array(val),
        serde_json::Value::Object(obj) => is_meta_object(obj),
        _ => false,
    }
}

pub(crate) fn to_alias_value(val: &serde_json::Value) -> Option<AliasValue> {
    match val {
        serde_json::Value::String(s) => Some(AliasValue::Str(s.clone())),
        serde_json::Value::Array(_) => {
            if let Some(argv) = exec_command_argv(val) {
                Some(AliasValue::Exec(argv))
            } else if let Some(paths) = sequence_command_paths(val) {
                Some(AliasValue::Sequence(paths))
            } else {
                join_command_array(val).map(AliasValue::Str)
            }
        }
        serde_json::Value::Object(_) => serde_json::from_value(val.clone()).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::to_alias_definition;
    use crate::model::{AliasValue, Command, Mode};
    use crate::resolve::render_command;
    use serde_json::json;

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
    fn is_meta_object_true() {
        let obj = json!({"--cmd": "echo hello"}).as_object().unwrap().clone();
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
        let data = json!({"deploy": {"--cmd": "deploy.sh", "--cwd": "/app"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        assert_eq!(result.len(), 1);
        assert!(result["deploy"].as_object().unwrap().contains_key("--cmd"));
    }

    #[test]
    fn filter_leaf_mutual_exclusion_drops_cmd_keeps_children() {
        // 既有 --cmd 又有普通子键 → 忽略 --cmd，保留子节点作为分组。
        let data = json!({
            "deploy": {
                "--cmd": "echo default",
                "--cwd": "/app",
                "prod": "echo prod",
                "dev": "echo dev"
            }
        })
        .as_object()
        .unwrap()
        .clone();
        let result = filter_invalid_keys(&data);
        let deploy = result["deploy"].as_object().unwrap();
        assert!(!deploy.contains_key("--cmd"));
        assert_eq!(deploy["--cwd"], json!("/app"));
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
        assert!(is_alias_value(&json!({"--cmd": "build.sh"})));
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
        let result = to_alias_value(&json!({"--cmd": "npm run build", "--cwd": "/proj"}));
        match result {
            Some(AliasValue::Meta { cmd, cwd, .. }) => {
                assert_eq!(render_command(&cmd), "npm run build");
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
        let result = to_alias_value(&json!({"--cmd": "byk build", "--recursive": true}));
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
        let result = to_alias_value(&json!({"--cmd": "byk build"}));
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
        let result = to_alias_value(&json!({"--cmd": "byk build", "--recursive": "true"}));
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
        let result = to_alias_value(&json!({"--cmd": "byk build", "--recursive": []}));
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
        let av = to_alias_value(&json!({"--cmd": "byk build", "--recursive": true})).unwrap();
        assert!(to_alias_definition(&av).recursive);
    }

    #[test]
    fn definition_from_str() {
        let av = AliasValue::Str("echo hello".into());
        let def = to_alias_definition(&av);
        assert_eq!(render_command(&def.command), "echo hello");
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
        assert_eq!(render_command(&def.command), "build");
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
        let data = json!({"group": {"--paths": ["./bin"], "hi": "echo hi"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        let group = result["group"].as_object().unwrap();
        assert_eq!(group["--paths"], json!(["./bin"]));
    }

    #[test]
    fn filter_drops_other_arrays_in_groups() {
        let data = json!({"group": {"--custom": [1], "hi": "echo hi"}})
            .as_object()
            .unwrap()
            .clone();
        let result = filter_invalid_keys(&data);
        let group = result["group"].as_object().unwrap();
        assert!(!group.contains_key("--custom"));
    }

    #[test]
    fn joins_command_array_with_single_spaces() {
        assert_eq!(
            join_command_array(&json!(["echo hello &&", "echo world"])).as_deref(),
            Some("echo hello && echo world")
        );
        assert_eq!(
            join_command_array(&json!([0, "echo hello &&", "echo world"])).as_deref(),
            Some("echo hello && echo world")
        );
        assert_eq!(
            join_command_array(&json!(["only"])).as_deref(),
            Some("only")
        );
        assert_eq!(
            join_command_array(&json!([0, "only"])).as_deref(),
            Some("only")
        );
        assert_eq!(
            join_command_array(&json!(["a ", "b"])).as_deref(),
            Some("a  b")
        );
        assert_eq!(join_command_array(&json!([])), None);
        assert_eq!(join_command_array(&json!([0])), None);
        assert_eq!(join_command_array(&json!([0, "ok", 42])), None);
        assert_eq!(join_command_array(&json!(["ok", 42])), None);
        assert_eq!(join_command_array(&json!([1, "ok"])), None);
        assert_eq!(join_command_array(&json!([2, "ok"])), None);
        assert_eq!(join_command_array(&json!("plain")), None);
    }

    #[test]
    fn normalizes_command_arrays_recursively() {
        let mut data = json!({
            "hello": ["echo hello &&", "echo world"],
            "tagged": [0, "echo tagged &&", "echo done"],
            "seq": [2, "dev.lint", "dev.test"],
            "meta": {"--cmd": ["a", "b"], "--desc": "x"},
            "metaTagged": {"--cmd": [0, "a", "b"], "--desc": "x"},
            "metaSeq": {"--cmd": [2, "dev.lint"], "--desc": "x"},
            "group": {"nested": ["echo", "{name}"]},
            "bad": ["ok", 1],
            "empty": [],
            "--paths": ["./bin"]
        })
        .as_object()
        .unwrap()
        .clone();
        normalize_command_arrays(&mut data);

        assert_eq!(data["hello"], json!("echo hello && echo world"));
        assert_eq!(data["tagged"], json!("echo tagged && echo done"));
        assert_eq!(data["seq"], json!([2, "dev.lint", "dev.test"]));
        assert_eq!(data["meta"]["--cmd"], json!("a b"));
        assert_eq!(data["metaTagged"]["--cmd"], json!("a b"));
        assert_eq!(data["metaSeq"]["--cmd"], json!([2, "dev.lint"]));
        assert_eq!(data["group"]["nested"], json!("echo {name}"));
        assert_eq!(data["bad"], json!(["ok", 1]));
        assert_eq!(data["empty"], json!([]));
        assert_eq!(data["--paths"], json!(["./bin"]));
    }

    #[test]
    fn exec_array_is_not_joined_and_becomes_exec_value() {
        let mut data = json!({
            "run": [1, "cargo", "run"],
            "meta": {"--cmd": [1, "cargo", "test"], "--desc": "x"},
        })
        .as_object()
        .unwrap()
        .clone();
        normalize_command_arrays(&mut data);
        assert_eq!(data["run"], json!([1, "cargo", "run"]));
        assert_eq!(data["meta"]["--cmd"], json!([1, "cargo", "test"]));

        let filtered = filter_invalid_keys(&data);
        assert_eq!(filtered["run"], json!([1, "cargo", "run"]));

        match to_alias_value(&filtered["run"]) {
            Some(AliasValue::Exec(argv)) => assert_eq!(argv, vec!["cargo", "run"]),
            _ => panic!("Expected Exec"),
        }
        match to_alias_value(&filtered["meta"]) {
            Some(AliasValue::Meta { cmd, .. }) => {
                assert_eq!(cmd, Command::Exec(vec!["cargo".into(), "test".into()]));
            }
            _ => panic!("Expected Meta"),
        }
    }

    #[test]
    fn tagged_join_arrays_are_valid_alias_values() {
        for good in [json!([0, "cargo", "run"]), json!(["cargo", "run"])] {
            assert!(is_command_array(&good), "{good}");
            assert!(is_alias_value(&good), "{good}");
            assert!(matches!(
                to_alias_value(&good),
                Some(AliasValue::Str(command)) if command == "cargo run"
            ));
        }
    }

    #[test]
    fn sequence_arrays_are_valid_alias_values() {
        let value = json!([2, "dev.lint", "dev.test"]);
        assert!(is_command_array(&value));
        assert!(is_alias_value(&value));
        assert_eq!(join_command_array(&value), None);
        assert_eq!(exec_command_argv(&value), None);
        assert!(matches!(
            to_alias_value(&value),
            Some(AliasValue::Sequence(paths))
                if paths == vec!["dev.lint".to_string(), "dev.test".to_string()]
        ));

        let data = json!({"all": [2, "dev.lint", "dev.test"]})
            .as_object()
            .unwrap()
            .clone();
        let filtered = filter_invalid_keys(&data);
        assert_eq!(filtered["all"], value);
    }

    #[test]
    fn relative_sequence_arrays_are_command_arrays_but_need_scan_expansion() {
        let value = json!([3, "lint", "nested.test"]);
        assert!(is_command_array(&value));
        assert_eq!(
            relative_sequence_paths(&value),
            Some(vec!["lint".to_string(), "nested.test".to_string()])
        );
        assert_eq!(sequence_command_paths(&value), None);
        // 扫描期会先展开成编号 2；未展开时不能直接当别名值使用
        assert!(to_alias_value(&value).is_none());

        let data = json!({"all": [3, "lint"]}).as_object().unwrap().clone();
        let filtered = filter_invalid_keys(&data);
        assert_eq!(filtered["all"], json!([3, "lint"]));
    }

    #[test]
    fn invalid_command_arrays_are_not_alias_values() {
        for bad in [
            json!([0]),
            json!([0, "cargo", 1]),
            json!([1]),
            json!([1, ""]),
            json!([1, "cargo", 1]),
            json!([1, "cargo", "run", 2]),
            json!([2]),
            json!([2, ""]),
            json!([2, "cargo", 1]),
            json!([3]),
            json!([3, ""]),
            json!([3, "cargo", 1]),
        ] {
            assert!(!is_command_array(&bad), "{bad}");
            assert!(!is_alias_value(&bad), "{bad}");
            assert!(to_alias_value(&bad).is_none(), "{bad}");
        }
    }
}
