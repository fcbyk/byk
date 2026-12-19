//! 占位符解析：`{xxx}` 具名、`{{xxx}}` 可选透传、`{xxx?}` 条件渲染、
//! `${args}` / `${N}` / `${...args}` 系统占位符。

use std::collections::{HashMap, HashSet};

use crate::utils::quote::{join, normalize_spaces, quote};

/// 收集模板中所有唯一占位符，保持首次出现顺序。
///
/// 通过括号计数处理嵌套占位符（如 `{a?{b?x:y}:z}`），
/// 对 `${...}` 系列用独立规则避免与 `{` 计数混淆。
pub fn collect_placeholders(template: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut result: Vec<String> = Vec::new();
    let chars: Vec<char> = template.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        if chars[i] == '$' && i + 1 < len && chars[i + 1] == '{' {
            let start = i;
            let mut j = i + 2;
            while j < len && chars[j] != '}' {
                j += 1;
            }
            if j < len {
                let ph: String = chars[start..=j].iter().collect();
                if seen.insert(ph.clone()) {
                    result.push(ph);
                }
                i = j + 1;
                continue;
            }
        } else if chars[i] == '{' && i + 1 < len {
            let start = i;
            let mut depth = 1;
            let mut j = i + 1;
            while j < len && depth > 0 {
                if chars[j] == '{' {
                    depth += 1;
                } else if chars[j] == '}' {
                    depth -= 1;
                }
                j += 1;
            }
            let ph: String = chars[start..j].iter().collect();
            if seen.insert(ph.clone()) {
                result.push(ph.clone());
            }
            // 递归扫描内部占位符（{{...}} 除外）
            let is_double = ph.starts_with("{{") && ph.ends_with("}}");
            if !is_double && j >= start + 3 {
                let inner: String = chars[start + 1..j - 1].iter().collect();
                for iph in collect_placeholders(&inner) {
                    if seen.insert(iph.clone()) {
                        result.push(iph);
                    }
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    result
}

pub(crate) fn split_ternary(s: &str) -> (String, String, String) {
    let q_idx = match s.find('?') {
        Some(i) => i,
        None => return (s.to_string(), String::new(), String::new()),
    };
    let key = s[..q_idx].to_string();
    let branches = &s[q_idx + 1..];

    if branches.is_empty() {
        return (key.clone(), key.clone(), String::new());
    }

    let chars: Vec<char> = branches.chars().collect();
    let mut depth: i32 = 0;
    for (i, ch) in chars.iter().enumerate() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            ':' if depth == 0 => {
                return (
                    key,
                    branches[..i].to_string(),
                    branches[i + 1..].to_string(),
                );
            }
            _ => {}
        }
    }

    (key, branches.to_string(), String::new())
}

/// 展开占位符值里引用的其他占位符，带循环检测。
fn resolve_nested(value: &str, resolved: &HashMap<String, String>) -> String {
    let mut visited = HashSet::new();
    resolve_nested_impl(value, resolved, &mut visited)
}

fn resolve_nested_impl(
    value: &str,
    resolved: &HashMap<String, String>,
    visited: &mut HashSet<String>,
) -> String {
    let mut result = value.to_string();
    let mut keys: Vec<&String> = resolved.keys().collect();
    keys.sort_by_key(|b| std::cmp::Reverse(b.len()));
    for placeholder in &keys {
        if result.contains(*placeholder) {
            if !visited.insert((*placeholder).clone()) {
                continue; // 循环引用，跳过
            }
            let replacement = resolve_nested_impl(&resolved[*placeholder], resolved, visited);
            result = result.replace(*placeholder, &replacement);
        }
    }
    result
}

/// 解析单个占位符（`${...args}` 除外），结果写入 resolved。
///
/// 落到 resolved 里的字符串分两类：用户输入（`${N}` / `{xxx}` / `{{xxx}}` /
/// `${args}`）在插入时就已经按 shell 规则包裹好，并登记进 `literal`；模板
/// 片段（三元分支文本）保持原样，留给后面的嵌套展开。
fn resolve_placeholder(
    ph: &str,
    args: &[String],
    consumed: &mut HashSet<usize>,
    resolved: &mut HashMap<String, String>,
    literal: &mut HashSet<String>,
) {
    // {} 是 find 命令语法（find . -exec ... {} +），不是别名占位符
    if ph == "{}" {
        return;
    }

    if ph == "${args}" {
        resolved.insert(ph.to_string(), join(args));
        literal.insert(ph.to_string());
        return;
    }

    if ph.starts_with("${") && ph.ends_with('}') {
        let inner = &ph[2..ph.len() - 1];
        // `${name}` 是变量语法（内置或未定义），归变量层处理；
        // 这里只认位置参数 `${N}`，其余原样保留，避免把未定义变量清空。
        if let Ok(idx) = inner.parse::<usize>() {
            if idx < args.len() {
                resolved.insert(ph.to_string(), quote(&args[idx]));
                literal.insert(ph.to_string());
                consumed.insert(idx);
            } else {
                resolved.insert(ph.to_string(), String::new());
            }
        }
        return;
    }

    if ph.starts_with("{{") && ph.ends_with("}}") {
        let key = &ph[2..ph.len() - 2];
        for (i, arg) in args.iter().enumerate() {
            if arg == key {
                consumed.insert(i);
                let rendered = if i + 1 < args.len() {
                    consumed.insert(i + 1);
                    format!("{} {}", key, quote(&args[i + 1]))
                } else {
                    key.to_string()
                };
                resolved.insert(ph.to_string(), rendered);
                literal.insert(ph.to_string());
                return;
            }
        }
        resolved.insert(ph.to_string(), String::new());
        return;
    }

    if ph.contains('?') {
        let inner = &ph[1..ph.len() - 1];
        let (key, true_branch, false_branch) = split_ternary(inner);
        for (i, arg) in args.iter().enumerate() {
            if *arg == key {
                consumed.insert(i);
                resolved.insert(ph.to_string(), true_branch);
                return;
            }
        }
        resolved.insert(ph.to_string(), false_branch);
        return;
    }

    let key = &ph[1..ph.len() - 1];
    for (i, arg) in args.iter().enumerate() {
        if arg == key {
            consumed.insert(i);
            if i + 1 < args.len() {
                resolved.insert(ph.to_string(), quote(&args[i + 1]));
                literal.insert(ph.to_string());
                consumed.insert(i + 1);
            } else {
                resolved.insert(ph.to_string(), String::new());
            }
            return;
        }
    }
    resolved.insert(ph.to_string(), String::new());
}

/// 解析占位符，返回最终命令与「占位符 → 值」映射（交互模式回显用）。
///
/// 命令里没有占位符时不接收参数；透传必须显式写 `${args}` 或 `${...args}`。
///
/// 返回的命令可以直接交给 `sh -c`：参数值在插入时已按 shell 规则包裹，
/// 边界（空格、空串、`;`、通配符、反斜杠）不会丢。
pub fn parse_alias_arguments_with_mapping(
    command: &str,
    args: &[String],
    pre_consumed: &[usize],
) -> (String, HashMap<String, String>) {
    let placeholders = collect_placeholders(command);

    // 无占位符 → 不接受参数；多写的直接丢弃
    if placeholders.is_empty() {
        return (command.to_string(), HashMap::new());
    }

    let mut consumed: HashSet<usize> = pre_consumed.iter().cloned().collect();
    let mut resolved: HashMap<String, String> = HashMap::new();
    let mut literal: HashSet<String> = HashSet::new();
    let mut has_rest = false;

    // 第一趟：解析所有占位符
    for ph in &placeholders {
        if ph == "${...args}" {
            has_rest = true;
            continue;
        }
        resolve_placeholder(ph, args, &mut consumed, &mut resolved, &mut literal);
    }

    // ${...args} 依赖消费集合，最后计算
    if has_rest {
        let rest: Vec<String> = args
            .iter()
            .enumerate()
            .filter(|(i, _)| !consumed.contains(i))
            .map(|(_, a)| a.clone())
            .collect();
        resolved.insert("${...args}".to_string(), join(&rest));
        literal.insert("${...args}".to_string());
    }

    // 递归展开 resolved 中的嵌套占位符；用户输入不参与——那是原文，
    // 展开它等于把参数内容当成模板再执行一遍。
    let keys: Vec<String> = resolved.keys().cloned().collect();
    for key in &keys {
        if literal.contains(key) {
            continue;
        }
        let expanded = resolve_nested(&resolved[key], &resolved);
        resolved.insert(key.clone(), expanded);
    }

    // 第二趟：模板替换，长的先替换
    let mut result = command.to_string();
    let mut sorted: Vec<&String> = resolved.keys().collect();
    sorted.sort_by_key(|b| std::cmp::Reverse(b.len()));
    for ph in &sorted {
        result = result.replace(*ph, &resolved[*ph]);
    }

    (normalize_spaces(&result), resolved)
}

/// 直接执行数组里单个占位符的解析结果。
pub(crate) enum ExecValue {
    /// 取到的单个值（数据本身可能是空串）
    Scalar(String),
    /// 数组型占位符：`${args}` / `${...args}` / `{{key}}`
    Array(Vec<String>),
    /// 没取到数据
    Empty,
}

impl ExecValue {
    /// 普通 item 里的渲染：数组按空格拼成一个字符串。
    fn render(&self) -> String {
        match self {
            ExecValue::Scalar(text) => text.clone(),
            ExecValue::Array(items) => items.join(" "),
            ExecValue::Empty => String::new(),
        }
    }
}

/// 展开 item：`@` 后恰好是一个占位符，整项严格匹配。
fn spread_placeholder(item: &str) -> Option<&str> {
    let rest = item.strip_prefix('@')?;
    let placeholders = collect_placeholders(rest);
    (placeholders.len() == 1 && placeholders[0].as_str() == rest).then_some(rest)
}

/// 单遍替换 item 里的占位符；已插入的值不再参与扫描。
fn substitute_exec_item(item: &str, rendered: &[(String, String)]) -> String {
    let mut out = String::with_capacity(item.len());
    let mut rest = item;
    while !rest.is_empty() {
        if let Some((ph, value)) = rendered
            .iter()
            .find(|(ph, _)| rest.starts_with(ph.as_str()))
        {
            out.push_str(value);
            rest = &rest[ph.len()..];
            continue;
        }
        let ch = rest.chars().next().unwrap_or_default();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn resolve_exec_placeholder(
    ph: &str,
    args: &[String],
    consumed: &mut HashSet<usize>,
    values: &mut HashMap<String, ExecValue>,
    literal: &mut HashSet<String>,
) {
    // {} 是 find 命令语法，不是别名占位符
    if ph == "{}" {
        return;
    }

    if ph == "${args}" {
        values.insert(ph.to_string(), ExecValue::Array(args.to_vec()));
        literal.insert(ph.to_string());
        return;
    }

    if ph.starts_with("${") && ph.ends_with('}') {
        let inner = &ph[2..ph.len() - 1];
        if let Ok(idx) = inner.parse::<usize>() {
            if idx < args.len() {
                values.insert(ph.to_string(), ExecValue::Scalar(args[idx].clone()));
                literal.insert(ph.to_string());
                consumed.insert(idx);
            } else {
                values.insert(ph.to_string(), ExecValue::Empty);
            }
        }
        return;
    }

    if ph.starts_with("{{") && ph.ends_with("}}") {
        let key = &ph[2..ph.len() - 2];
        for (i, arg) in args.iter().enumerate() {
            if arg == key {
                consumed.insert(i);
                let mut pair = vec![key.to_string()];
                if i + 1 < args.len() {
                    consumed.insert(i + 1);
                    pair.push(args[i + 1].clone());
                }
                values.insert(ph.to_string(), ExecValue::Array(pair));
                literal.insert(ph.to_string());
                return;
            }
        }
        values.insert(ph.to_string(), ExecValue::Array(Vec::new()));
        return;
    }

    if ph.contains('?') {
        let inner = &ph[1..ph.len() - 1];
        let (key, true_branch, false_branch) = split_ternary(inner);
        let matched = args.iter().position(|arg| *arg == key);
        if let Some(i) = matched {
            consumed.insert(i);
        }
        let branch = if matched.is_some() {
            true_branch
        } else {
            false_branch
        };
        let value = if branch.is_empty() {
            ExecValue::Empty
        } else {
            ExecValue::Scalar(branch)
        };
        values.insert(ph.to_string(), value);
        return;
    }

    let key = &ph[1..ph.len() - 1];
    for (i, arg) in args.iter().enumerate() {
        if arg == key {
            consumed.insert(i);
            if i + 1 < args.len() {
                consumed.insert(i + 1);
                values.insert(ph.to_string(), ExecValue::Scalar(args[i + 1].clone()));
                literal.insert(ph.to_string());
            } else {
                values.insert(ph.to_string(), ExecValue::Empty);
            }
            return;
        }
    }
    values.insert(ph.to_string(), ExecValue::Empty);
}

/// 展开三元分支里的嵌套占位符（交互模式复用）。
pub(crate) fn expand_nested_exec(text: &str, values: &HashMap<String, ExecValue>) -> String {
    let mut visited = HashSet::new();
    resolve_nested_exec_impl(text, values, &mut visited)
}

fn resolve_nested_exec_impl(
    text: &str,
    values: &HashMap<String, ExecValue>,
    visited: &mut HashSet<String>,
) -> String {
    let mut result = text.to_string();
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    for placeholder in keys {
        if result.contains(placeholder.as_str()) {
            if !visited.insert(placeholder.clone()) {
                continue;
            }
            let replacement =
                resolve_nested_exec_impl(&values[placeholder].render(), values, visited);
            result = result.replace(placeholder.as_str(), &replacement);
        }
    }
    result
}

/// 收集模板里所有唯一占位符，保持首次出现顺序。
pub(crate) fn collect_exec_placeholders(template: &[String]) -> Vec<String> {
    let mut placeholders: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for item in template {
        for ph in collect_placeholders(item) {
            if seen.insert(ph.clone()) {
                placeholders.push(ph);
            }
        }
    }
    placeholders
}

/// 按 CLI 参数解析占位符（含 `${...args}` 的消费集合与三元分支的嵌套展开）。
pub(crate) fn resolve_exec_values(
    placeholders: &[String],
    args: &[String],
) -> HashMap<String, ExecValue> {
    let mut consumed: HashSet<usize> = HashSet::new();
    let mut values: HashMap<String, ExecValue> = HashMap::new();
    let mut literal: HashSet<String> = HashSet::new();
    let mut has_rest = false;

    for ph in placeholders {
        if ph == "${...args}" {
            has_rest = true;
            continue;
        }
        resolve_exec_placeholder(ph, args, &mut consumed, &mut values, &mut literal);
    }

    if has_rest {
        let rest: Vec<String> = args
            .iter()
            .enumerate()
            .filter(|(i, _)| !consumed.contains(i))
            .map(|(_, arg)| arg.clone())
            .collect();
        values.insert("${...args}".to_string(), ExecValue::Array(rest));
        literal.insert("${...args}".to_string());
    }

    // 三元分支里的嵌套占位符展开；用户输入不参与
    let keys: Vec<String> = values.keys().cloned().collect();
    for key in &keys {
        if literal.contains(key) {
            continue;
        }
        if let Some(ExecValue::Scalar(text)) = values.get(key) {
            let expanded = expand_nested_exec(text, &values);
            values.insert(key.clone(), ExecValue::Scalar(expanded));
        }
    }
    values
}

/// 按已解析的占位符值渲染模板：普通 item 原地替换，`@` + 单个占位符按数组展开。
pub(crate) fn render_exec_argv(
    template: &[String],
    values: &HashMap<String, ExecValue>,
) -> Vec<String> {
    let mut rendered: Vec<(String, String)> = values
        .iter()
        .map(|(ph, value)| (ph.clone(), value.render()))
        .collect();
    rendered.sort_by_key(|(ph, _)| std::cmp::Reverse(ph.len()));

    let mut out: Vec<String> = Vec::new();
    for item in template {
        if let Some(ph) = spread_placeholder(item)
            && let Some(value) = values.get(ph)
        {
            match value {
                ExecValue::Scalar(text) => out.push(text.clone()),
                ExecValue::Array(items) => out.extend(items.iter().cloned()),
                ExecValue::Empty => {}
            }
            continue;
        }
        out.push(substitute_exec_item(item, &rendered));
    }
    out
}

/// 解析直接执行数组的占位符，返回最终 argv。
///
/// 每个 item 在原位置替换，不加 shell 引号、不折叠空白；`@` 加单个占位符的
/// item 按数组展开，空数组整个 item 消失。多余 CLI 参数没有占位符时丢弃。
pub fn resolve_exec_argv(template: &[String], args: &[String]) -> Vec<String> {
    let placeholders = collect_exec_placeholders(template);
    if placeholders.is_empty() {
        return template.to_vec();
    }
    let values = resolve_exec_values(&placeholders, args);
    render_exec_argv(template, &values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_named_placeholder() {
        let result = collect_placeholders("echo {name}");
        assert_eq!(result, vec!["{name}"]);
    }

    #[test]
    fn collect_multiple_placeholders() {
        let result = collect_placeholders("{cmd} --flag {arg}");
        assert_eq!(result, vec!["{cmd}", "{arg}"]);
    }

    #[test]
    fn collect_dollar_args() {
        let result = collect_placeholders("echo ${args}");
        assert_eq!(result, vec!["${args}"]);
    }

    #[test]
    fn collect_dollar_positional() {
        let result = collect_placeholders("cp ${0} ${1}");
        assert_eq!(result, vec!["${0}", "${1}"]);
    }

    #[test]
    fn collect_dollar_rest_args() {
        let result = collect_placeholders("run ${...args}");
        assert_eq!(result, vec!["${...args}"]);
    }

    #[test]
    fn collect_optional_placeholder() {
        let result = collect_placeholders("echo {{name}}");
        assert_eq!(result, vec!["{{name}}"]);
    }

    #[test]
    fn collect_conditional_placeholder() {
        let result = collect_placeholders("{debug?--verbose:}");
        assert_eq!(result, vec!["{debug?--verbose:}"]);
    }

    #[test]
    fn collect_nested_placeholder() {
        let result = collect_placeholders("{a?{b}:{c}}");
        // 外层 {a?{b}:{c}} + 内层 {b} 和 {c}
        assert!(result.contains(&"{a?{b}:{c}}".to_string()));
        assert!(result.contains(&"{b}".to_string()));
        assert!(result.contains(&"{c}".to_string()));
    }

    #[test]
    fn collect_deduplicates() {
        let result = collect_placeholders("{x} {x} {y}");
        assert_eq!(result, vec!["{x}", "{y}"]);
    }

    #[test]
    fn collect_skip_curly_find_syntax() {
        // {} 会被 collect_placeholders 收集（跳过逻辑在 resolve_placeholder 中处理）
        let result = collect_placeholders("find . -exec {} \\;");
        assert_eq!(result, vec!["{}"]);
    }

    #[test]
    fn collect_double_curly_no_recursion() {
        // {{...}} 内部不递归扫描
        let result = collect_placeholders("echo {{name}}");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0], "{{name}}");
    }

    #[test]
    fn collect_no_placeholders() {
        assert!(collect_placeholders("just a command").is_empty());
    }

    #[test]
    fn collect_empty_template() {
        assert!(collect_placeholders("").is_empty());
    }

    #[test]
    fn split_no_question_mark() {
        let (key, t, f) = split_ternary("simple");
        assert_eq!(key, "simple");
        assert!(t.is_empty());
        assert!(f.is_empty());
    }

    #[test]
    fn split_simple_ternary() {
        let (key, t, f) = split_ternary("debug?--verbose:");
        assert_eq!(key, "debug");
        assert_eq!(t, "--verbose");
        assert!(f.is_empty());
    }

    #[test]
    fn split_ternary_with_false_branch() {
        let (key, t, f) = split_ternary("debug?--verbose:--quiet");
        assert_eq!(key, "debug");
        assert_eq!(t, "--verbose");
        assert_eq!(f, "--quiet");
    }

    #[test]
    fn split_empty_branches() {
        let (key, t, f) = split_ternary("flag?");
        assert_eq!(key, "flag");
        assert_eq!(t, "flag"); // 空分支 = key
        assert!(f.is_empty());
    }

    #[test]
    fn split_nested_braces() {
        let (key, t, f) = split_ternary("a?{b?x:y}:{c}");
        assert_eq!(key, "a");
        assert_eq!(t, "{b?x:y}");
        assert_eq!(f, "{c}");
    }

    #[test]
    fn split_no_colon() {
        let (key, t, f) = split_ternary("flag?value");
        assert_eq!(key, "flag");
        assert_eq!(t, "value");
        assert!(f.is_empty());
    }

    #[test]
    fn parse_no_placeholders_drops_args() {
        let args: Vec<String> = vec!["hello".into(), String::new(), "a; rm -rf /".into()];
        let (cmd, map) = parse_alias_arguments_with_mapping("echo", &args, &[]);
        assert_eq!(cmd, "echo");
        assert!(map.is_empty());
    }

    #[test]
    fn parse_no_placeholders_no_args() {
        let (cmd, map) = parse_alias_arguments_with_mapping("ls", &[], &[]);
        assert_eq!(cmd, "ls");
        assert!(map.is_empty());
    }

    #[test]
    fn parse_dollar_args() {
        let (cmd, map) = parse_alias_arguments_with_mapping(
            "echo ${args}",
            &["hello".into(), "world".into()],
            &[],
        );
        assert_eq!(cmd, "echo hello world");
        assert_eq!(map.get("${args}").unwrap(), "hello world");
    }

    #[test]
    fn parse_positional() {
        let (cmd, _) =
            parse_alias_arguments_with_mapping("cp ${0} ${1}", &["src".into(), "dst".into()], &[]);
        assert_eq!(cmd, "cp src dst");
    }

    #[test]
    fn parse_undefined_named_var_kept() {
        // `${NAME}` 属于变量语法，占位符层原样保留（交给 shell 或保持字面）
        let (cmd, map) = parse_alias_arguments_with_mapping("echo ${UNDEF}", &[], &[]);
        assert_eq!(cmd, "echo ${UNDEF}");
        assert!(map.is_empty());
    }

    #[test]
    fn parse_positional_out_of_range() {
        let (cmd, _) = parse_alias_arguments_with_mapping("echo ${5}", &["a".into()], &[]);
        assert_eq!(cmd, "echo");
    }

    #[test]
    fn parse_named_placeholder() {
        let (cmd, _) =
            parse_alias_arguments_with_mapping("{cmd}", &["cmd".into(), "build".into()], &[]);
        assert_eq!(cmd, "build");
    }

    #[test]
    fn parse_named_placeholder_not_matched() {
        let (cmd, _) = parse_alias_arguments_with_mapping("{missing}", &["other".into()], &[]);
        assert_eq!(cmd, "");
    }

    #[test]
    fn parse_conditional_true() {
        let (cmd, _) =
            parse_alias_arguments_with_mapping("{debug?--verbose:--quiet}", &["debug".into()], &[]);
        assert_eq!(cmd, "--verbose");
    }

    #[test]
    fn parse_conditional_false() {
        let (cmd, _) = parse_alias_arguments_with_mapping(
            "{debug?--verbose:--quiet}",
            &["release".into()],
            &[],
        );
        assert_eq!(cmd, "--quiet");
    }

    #[test]
    fn parse_dollar_rest_args() {
        let (cmd, _) = parse_alias_arguments_with_mapping(
            "run ${...args}",
            &["a".into(), "b".into(), "c".into()],
            &[],
        );
        assert_eq!(cmd, "run a b c");
    }

    #[test]
    fn parse_optional_placeholder_matched() {
        let (cmd, _) = parse_alias_arguments_with_mapping(
            "echo {{name}}",
            &["name".into(), "Alice".into()],
            &[],
        );
        assert_eq!(cmd, "echo name Alice");
    }

    #[test]
    fn parse_optional_placeholder_not_matched() {
        let (cmd, _) = parse_alias_arguments_with_mapping("echo {{name}}", &[], &[]);
        assert_eq!(cmd, "echo");
    }

    #[test]
    fn parse_dollar_args_quotes_each_element() {
        let (cmd, _) =
            parse_alias_arguments_with_mapping("probe ${args}", &["a b".into(), "c".into()], &[]);
        assert_eq!(cmd, format!("probe {} c", quote("a b")));
    }

    #[test]
    fn parse_positional_quote() {
        let (cmd, _) = parse_alias_arguments_with_mapping(
            "cp ${0} ${1}",
            &["my file".into(), "dst".into()],
            &[],
        );
        assert_eq!(cmd, format!("cp {} dst", quote("my file")));
    }

    #[test]
    fn parse_named_placeholder_quote() {
        let (cmd, _) = parse_alias_arguments_with_mapping(
            "cp {--src} /tmp",
            &["--src".into(), "a b".into()],
            &[],
        );
        assert_eq!(cmd, format!("cp {} /tmp", quote("a b")));
    }

    #[test]
    fn parse_ternary_branch_is_not_quoted() {
        // 分支是模板文本，不是用户输入
        let (cmd, _) = parse_alias_arguments_with_mapping(
            "jest {--coverage?--coverage:--no-coverage}",
            &["--coverage".into()],
            &[],
        );
        assert_eq!(cmd, "jest --coverage");
    }

    /// 参数边界必须原样穿过 `sh -c`：空格、空串、`;`、通配符都不能被拆开或重新解释。
    #[cfg(unix)]
    #[test]
    fn arguments_survive_sh_c() {
        let args: Vec<String> = vec![
            "my file.json".into(),
            String::new(),
            "a; echo INJECTED".into(),
            "*.json".into(),
            "it's".into(),
            r"C:\tmp\x".into(),
        ];
        let (cmd, _) = parse_alias_arguments_with_mapping("printf '<%s>\\n' ${args}", &args, &[]);

        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&cmd)
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "sh failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "<my file.json>\n<>\n<a; echo INJECTED>\n<*.json>\n<it's>\n<C:\\tmp\\x>\n"
        );
    }

    /// `${...args}` 只带走未被消耗的参数，且同样保持边界。
    #[cfg(unix)]
    #[test]
    fn rest_args_survive_sh_c() {
        let args: Vec<String> = vec!["--mode".into(), "dev".into(), "a b".into(), String::new()];
        let (cmd, _) =
            parse_alias_arguments_with_mapping("printf '<%s>\\n' {--mode} ${...args}", &args, &[]);

        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&cmd)
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "sh failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "<dev>\n<a b>\n<>\n");
    }

    // ---------- resolve_exec_argv ----------

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn exec_substitutes_scalar_placeholders_in_place() {
        let template = argv(&["cargo", "run", "--bin", "{name}"]);
        let out = resolve_exec_argv(&template, &argv(&["name", "app"]));
        assert_eq!(out, argv(&["cargo", "run", "--bin", "app"]));
    }

    #[test]
    fn exec_empty_scalar_keeps_empty_item() {
        let out = resolve_exec_argv(&argv(&["cmd", "{name}", "${5}"]), &[]);
        assert_eq!(out, argv(&["cmd", "", ""]));
    }

    #[test]
    fn exec_array_placeholder_in_plain_item_joins_with_spaces() {
        let out = resolve_exec_argv(&argv(&["echo", "${args}"]), &argv(&["a", "b c"]));
        assert_eq!(out, argv(&["echo", "a b c"]));

        let out = resolve_exec_argv(&argv(&["cmd", "{{flag}}"]), &argv(&["flag", "on"]));
        assert_eq!(out, argv(&["cmd", "flag on"]));
        let out = resolve_exec_argv(&argv(&["cmd", "{{flag}}"]), &[]);
        assert_eq!(out, argv(&["cmd", ""]));
    }

    #[test]
    fn exec_spread_args_into_separate_items() {
        let template = argv(&["cargo", "run", "@${args}"]);
        assert_eq!(
            resolve_exec_argv(&template, &argv(&["--release", "-q", "a b"])),
            argv(&["cargo", "run", "--release", "-q", "a b"])
        );
        assert_eq!(resolve_exec_argv(&template, &[]), argv(&["cargo", "run"]));
    }

    #[test]
    fn exec_spread_rest_args_after_named_placeholder() {
        let template = argv(&["git", "commit", "-m", "{msg}", "@${...args}"]);
        let out = resolve_exec_argv(&template, &argv(&["msg", "fix bug", "-a", "--amend"]));
        assert_eq!(
            out,
            argv(&["git", "commit", "-m", "fix bug", "-a", "--amend"])
        );
    }

    #[test]
    fn exec_spread_optional_named_pair() {
        let template = argv(&["cmd", "@{{flag}}"]);
        assert_eq!(
            resolve_exec_argv(&template, &argv(&["flag", "on"])),
            argv(&["cmd", "flag", "on"])
        );
        assert_eq!(resolve_exec_argv(&template, &[]), argv(&["cmd"]));
    }

    #[test]
    fn exec_spread_scalar_placeholder() {
        let template = argv(&["cmd", "@${0}"]);
        assert_eq!(
            resolve_exec_argv(&template, &argv(&["a"])),
            argv(&["cmd", "a"])
        );
        // 取到的数据本身是空串：仍是一个元素
        assert_eq!(
            resolve_exec_argv(&template, &argv(&[""])),
            argv(&["cmd", ""])
        );
        // 取不到数据：整个 item 消失
        assert_eq!(resolve_exec_argv(&template, &[]), argv(&["cmd"]));

        let named = argv(&["cmd", "@{name}"]);
        assert_eq!(resolve_exec_argv(&named, &[]), argv(&["cmd"]));
        assert_eq!(
            resolve_exec_argv(&named, &argv(&["name", ""])),
            argv(&["cmd", ""])
        );
    }

    #[test]
    fn exec_spread_conditional_branch() {
        let template = argv(&["cargo", "build", "@{release?--release:}"]);
        assert_eq!(
            resolve_exec_argv(&template, &argv(&["release"])),
            argv(&["cargo", "build", "--release"])
        );
        assert_eq!(resolve_exec_argv(&template, &[]), argv(&["cargo", "build"]));
    }

    #[test]
    fn exec_spread_requires_exact_single_placeholder() {
        // 有其他字符：展开失效，@ 变字面量
        let out = resolve_exec_argv(&argv(&["cmd", "x@${args}"]), &argv(&["a"]));
        assert_eq!(out, argv(&["cmd", "x@a"]));
        let out = resolve_exec_argv(&argv(&["cmd", "@${args}/y"]), &argv(&["a"]));
        assert_eq!(out, argv(&["cmd", "@a/y"]));
        // 多个占位符：展开失效
        let out = resolve_exec_argv(&argv(&["cmd", "@${0}${1}"]), &argv(&["a", "b"]));
        assert_eq!(out, argv(&["cmd", "@ab"]));
        // 未知占位符：保留原文
        let out = resolve_exec_argv(&argv(&["cmd", "@${unknown}"]), &argv(&["a"]));
        assert_eq!(out, argv(&["cmd", "@${unknown}"]));
    }

    #[test]
    fn exec_substitution_does_not_rescan_inserted_values() {
        let template = argv(&["cmd", "${0}", "${1}"]);
        let out = resolve_exec_argv(&template, &argv(&["{1}", "b"]));
        assert_eq!(out, argv(&["cmd", "{1}", "b"]));
    }

    #[test]
    fn exec_args_keeps_empty_argument_elements() {
        let template = argv(&["cmd", "@${args}"]);
        let out = resolve_exec_argv(&template, &argv(&["", "a"]));
        assert_eq!(out, argv(&["cmd", "", "a"]));
    }

    #[test]
    fn exec_nested_conditional_expands() {
        let template = argv(&["cmd", "{a?{b?x:y}:z}"]);
        let out = resolve_exec_argv(&template, &argv(&["a", "b"]));
        assert_eq!(out, argv(&["cmd", "x"]));
    }
}
