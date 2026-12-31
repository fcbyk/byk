//! 对象模式补全：`cli.*` / `alias.*` 的点路径、固定签名函数的枚举值，以及命令行函数的参数。
//!
//! 第一词含 `.` 即进入对象模式（与 `Cli::parse_from` 的判定一致）。点路径只补当前节点
//! 的直接 children，不跨层；对象节点只补到名字本身（不加尾点、也不加空格），用户自己敲
//! `.` 再触发下一层补全。固定签名函数只补枚举/布尔值，不补 `name=`（命名参数留给后续按
//! 使用体验再加）。含 `...args` 的命令行函数各有对应的参数补全行为。

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::ResolvedCompletion;
use crate::model::{Description, PathLayout};
use crate::object::params::{Param, split_named};
use crate::object::ref_file::{FileCommand, command_names, describe_command};
use crate::object::{
    ALIAS_BASE, ALIAS_FILE, ALIAS_PATHS, ALIAS_PREVIEW, ALIAS_RUN, CHECK, COMMAND_CURL,
    FileObjectPath, HASH_LOCK, HASH_REMOVE, HASH_STATUS, HASH_UPDATE, HASH_VERIFY, MAIN, Match,
    Node, REF, RESOLVE, ROOTS, SKILL_INSTALL, match_node, resolve_file_object_path, resolve_node,
};

/// 第一词是否走对象模式。
pub(super) fn is_object_mode(args: &[String]) -> bool {
    args.first().is_some_and(|word| word.contains('.'))
}

/// 对象模式的补全入口：`args` 是 byk 之后的全部词，最后一个是当前词（可能为空）。
pub(super) fn complete(args: &[String], layout: &PathLayout) -> ResolvedCompletion {
    let Some(first) = args.first() else {
        return empty();
    };
    if args.len() == 1 {
        return path_completion(first, layout);
    }

    // `ref.<name>` / `alias.anon` 是文件对象，按路径单独解析。
    let segments: Vec<String> = first.split('.').map(str::to_string).collect();
    if let Some(object_path) = resolve_file_object_path(&segments) {
        return file_object_completion(object_path, &args[1..], layout);
    }

    // 第一词已经敲完：按对象路径找到函数，再按它的参数形态补全。
    let Some(node) = resolve_node(first) else {
        return empty();
    };
    let words = &args[1..];
    if std::ptr::eq(node, &ALIAS_FILE) {
        return file_completion(words, layout);
    }
    if std::ptr::eq(node, &ALIAS_RUN) {
        return resolve_command_completion(words, layout);
    }
    if std::ptr::eq(node, &RESOLVE) {
        return resolve_command_completion(words, layout);
    }
    if std::ptr::eq(node, &MAIN) || std::ptr::eq(node, &ALIAS_PREVIEW) {
        // 参数与 `byk <args>` 相同：直接把补全交给主语法。
        return super::resolve_completion(words, layout);
    }
    let Some(callable) = &node.call else {
        return empty();
    };
    value_completion(node, callable.params, words)
}

/// `cli.command.curl` 的透传目标：`curl` 加已敲的参数（不含当前词）。
///
/// 只在没有候选且调用方要求委派（zsh）时使用，与别名末尾透传走同一套协议。
pub(super) fn delegation_target(args: &[String]) -> Option<Vec<String>> {
    let first = args.first()?;
    let node = resolve_node(first)?;
    if !std::ptr::eq(node, &COMMAND_CURL) {
        return None;
    }
    let (_, typed) = args[1..].split_last()?;
    let mut target = vec!["curl".to_string()];
    target.extend_from_slice(typed);
    Some(target)
}

fn empty() -> ResolvedCompletion {
    ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
        no_space: HashSet::new(),
        files_fallback: false,
    }
}

/// 点路径补全：当前词按最后一个 `.` 拆成父路径与当前段前缀。
fn path_completion(current: &str, layout: &PathLayout) -> ResolvedCompletion {
    let Some((parent, partial)) = current.rsplit_once('.') else {
        return empty();
    };
    if parent.is_empty() {
        return empty();
    }
    let segments: Vec<&str> = parent.split('.').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return empty();
    }

    // `ref.<name>.` / `alias.anon.` 之后补文件对象命令；`ref.` / `alias.ref.` 补已有 stem。
    let parent_segments: Vec<String> = segments
        .iter()
        .map(|segment| (*segment).to_string())
        .collect();
    if let Some(object_path) = resolve_file_object_path(&parent_segments) {
        return match object_path {
            FileObjectPath::File(_) => file_commands_completion(parent, partial),
            FileObjectPath::Command(..) => empty(),
        };
    }

    // 父路径按路由同一套规则解析（全名优先、唯一前缀）。候选保留用户已敲的父路径
    // （`c.` → `c.alias`），否则 shell 按当前词前缀过滤时会把规范全名 `cli.*` 全筛掉。
    let mut node = match match_node(ROOTS, segments[0]) {
        Match::One(node) => node,
        _ => return empty(),
    };
    for segment in &segments[1..] {
        node = match match_node(node.children, segment) {
            Match::One(child) => child,
            _ => return empty(),
        };
    }

    if std::ptr::eq(node, &REF) {
        return ref_targets_completion(parent, partial, layout);
    }

    let mut result = empty();
    for child in node.children {
        if !child.name.starts_with(partial) {
            continue;
        }
        if child.call.is_none() && child.children.is_empty() {
            continue;
        }
        let candidate = format!("{parent}.{}", child.name);
        // 对象节点补完不加空格：用户接着自己敲 `.` 进入下一层；可调用叶子正常加空格。
        if child.call.is_none() {
            result.no_space.insert(candidate.clone());
        }
        result.descriptions.insert(
            candidate.clone(),
            first_line(child.description.get()).to_string(),
        );
        result.candidates.push(candidate);
    }
    result.candidates.sort();
    result
}

fn split_current(words: &[String]) -> Option<(&str, &[String])> {
    let (current, previous) = words.split_last()?;
    Some((current.as_str(), previous))
}

/// `alias.file <path> ...`：目标交给 shell 原生路径补全，之后补动词、选项与已有 key。
fn file_completion(words: &[String], layout: &PathLayout) -> ResolvedCompletion {
    let Some((partial, previous)) = split_current(words) else {
        return empty();
    };
    if previous.is_empty() {
        return ResolvedCompletion {
            candidates: Vec::new(),
            descriptions: HashMap::new(),
            no_space: HashSet::new(),
            files_fallback: true,
        };
    }
    let candidates = crate::file::complete::complete(previous, partial, layout);
    let mut result = empty();
    for candidate in candidates {
        if let Some(description) = crate::file::complete::describe(&candidate) {
            result
                .descriptions
                .insert(candidate.clone(), description.to_string());
        }
        result.candidates.push(candidate);
    }
    result
}

/// 文件对象：自身补别名 key，命令补参数或命令名。
fn file_object_completion(
    object_path: FileObjectPath,
    words: &[String],
    layout: &PathLayout,
) -> ResolvedCompletion {
    let Some((partial, previous)) = split_current(words) else {
        return empty();
    };
    match object_path {
        FileObjectPath::File(object) => {
            let path = object.target(layout).path;
            keys_completion(&path, previous, partial, layout)
        }
        FileObjectPath::Command(object, command) => match command {
            // `help` 不接受参数，后面没有候选。
            FileCommand::Help => empty(),
            FileCommand::Verb(verb) => {
                let path = object.target(layout).path;
                let candidates =
                    crate::file::complete::complete_verb(verb, &path, previous, partial, layout);
                let mut result = empty();
                for candidate in candidates {
                    if let Some(description) = crate::file::complete::describe(&candidate) {
                        result
                            .descriptions
                            .insert(candidate.clone(), description.to_string());
                    }
                    result.candidates.push(candidate);
                }
                result
            }
        },
    }
}

/// `ref.<partial>` / `alias.ref.<partial>`：列 base 目录里已有的文件名主干，候选保留用户已敲的父路径。
fn ref_targets_completion(parent: &str, partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    let mut result = empty();
    for candidate in crate::file::complete::complete_base_stems(partial, layout) {
        // 匿名文件由 `alias.anon` 负责，不在 ref 的子节点里。
        if candidate == "." {
            continue;
        }
        let full = format!("{parent}.{candidate}");
        if let Some(description) = crate::file::complete::describe_target(&candidate, layout) {
            result.descriptions.insert(full.clone(), description);
        }
        result.candidates.push(full);
    }
    result.candidates.sort();
    result
}

/// `ref.<name>.` / `alias.anon.` 之后补文件对象命令。
fn file_commands_completion(parent: &str, partial: &str) -> ResolvedCompletion {
    let mut result = empty();
    for name in command_names() {
        if !name.starts_with(partial) {
            continue;
        }
        let candidate = format!("{parent}.{name}");
        if let Some(description) = describe_command(name) {
            result
                .descriptions
                .insert(candidate.clone(), description.to_string());
        }
        result.candidates.push(candidate);
    }
    result.candidates.sort();
    result
}

/// `alias.run(path, ...args)` / `alias.resolve(path, ...args)`：首参补文件路径，之后补该文件里的别名 key。
fn resolve_command_completion(words: &[String], layout: &PathLayout) -> ResolvedCompletion {
    let Some((partial, previous)) = split_current(words) else {
        return empty();
    };
    if previous.is_empty() {
        return ResolvedCompletion {
            candidates: Vec::new(),
            descriptions: HashMap::new(),
            no_space: HashSet::new(),
            files_fallback: true,
        };
    }
    let Some(path) = crate::resolve::locate_alias_file(&previous[0]).ok() else {
        return empty();
    };
    keys_completion(&path, &previous[1..], partial, layout)
}

/// 按别名文件路径与已敲的别名路径段补 key；文件或分组不存在时无候选。
fn keys_completion(
    path: &std::path::Path,
    segments: &[String],
    partial: &str,
    layout: &PathLayout,
) -> ResolvedCompletion {
    let Some(file) = crate::resolve::load_file_at_path(layout, path).ok() else {
        return empty();
    };
    let mut current = &file.aliases;
    for part in segments {
        match current.get(part) {
            Some(Value::Object(inner)) => current = inner,
            _ => return empty(),
        }
    }
    scope_keys_completion(current, partial, "")
}

/// 某个别名对象下的 key 候选；`prefix` 是候选前面固定的部分。
fn scope_keys_completion(
    current: &serde_json::Map<String, Value>,
    partial: &str,
    prefix: &str,
) -> ResolvedCompletion {
    let mut result = empty();
    for (key, value) in current {
        if crate::resolve::is_metadata_key(key) || !key.starts_with(partial) {
            continue;
        }
        let candidate = format!("{prefix}{key}");
        if let Some(description) = alias_summary(value) {
            result.descriptions.insert(candidate.clone(), description);
        }
        result.candidates.push(candidate);
    }
    result.candidates.sort();
    result
}

/// 候选摘要：分组看 `--desc`，叶子看 `--cmd`；都没有就不给描述。
fn alias_summary(value: &Value) -> Option<String> {
    if let Some(description) = value
        .as_object()
        .and_then(|object| object.get("--desc"))
        .and_then(Description::from_json)
        .and_then(|description| description.text().map(str::to_string))
    {
        return Some(description);
    }

    match value {
        Value::String(command) => Some(command.clone()),
        Value::Object(object) => object
            .get("--cmd")
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

/// 固定签名函数的参数值补全：静态枚举/布尔、动态域名值，以及路径参数交给 shell 原生补全。
///
/// 槽位模型与 `params::parse` 一致：命名参数先占槽，位置 token 按声明顺序填入未占用的槽。
fn value_completion(
    node: &'static Node,
    params: &'static [Param],
    words: &[String],
) -> ResolvedCompletion {
    // 含剩余参数的函数只按位置传值，v1 不补。
    if params.iter().any(|param| param.rest) {
        return empty();
    }
    let Some((current, previous)) = words.split_last() else {
        return empty();
    };

    let mut named_used = vec![false; params.len()];
    let mut positional_tokens: Vec<&str> = Vec::new();
    for token in previous {
        if let Some((key, _)) = split_named(token) {
            let Some(index) = params.iter().position(|param| param.name == key) else {
                // 未知命名参数：实际执行会报错，不再给误导性的候选。
                return empty();
            };
            if named_used[index] {
                return empty();
            }
            named_used[index] = true;
            continue;
        }
        positional_tokens.push(token);
    }

    // 当前词是 `name=value`：只补值，候选仍是完整 token（shell 会整词替换）。
    if let Some((key, value_prefix)) = split_named(current) {
        let Some(index) = params.iter().position(|param| param.name == key) else {
            return empty();
        };
        if named_used[index] {
            return empty();
        }
        let reserved = named_used.iter().filter(|used| **used).count() + 1;
        if positional_tokens.len() > params.len().saturating_sub(reserved) {
            return empty();
        }
        let name = params[index].name;
        let candidates = param_values(&params[index])
            .into_iter()
            .filter(|value| value.starts_with(value_prefix))
            .map(|value| format!("{name}={value}"))
            .collect();
        return ResolvedCompletion {
            candidates,
            descriptions: HashMap::new(),
            no_space: HashSet::new(),
            files_fallback: false,
        };
    }

    // 当前词是位置值：先填掉已有位置 token，再取下一个未占用槽位的枚举值，
    // 以及所有未占用参数的 `name=` 命名写法（带 `=` 与值区分，且补完不加空格）。
    let mut filled = named_used;
    for _ in positional_tokens {
        let Some(index) = filled.iter().position(|used| !used) else {
            return empty();
        };
        filled[index] = true;
    }
    let mut result = empty();
    if let Some(next) = filled.iter().position(|used| !used) {
        let param = &params[next];
        if is_path_param(node, param.name) {
            result.files_fallback = true;
        } else {
            result.candidates = param_values(param)
                .into_iter()
                .filter(|value| value.starts_with(current.as_str()))
                .collect();
        }
    }
    for (index, param) in params.iter().enumerate() {
        if filled[index] || !param.name.starts_with(current.as_str()) {
            continue;
        }
        let candidate = format!("{}=", param.name);
        result.no_space.insert(candidate.clone());
        result.candidates.push(candidate);
    }
    result
}

/// 某个参数的候选值：类型里写出的枚举或布尔值。
fn param_values(param: &Param) -> Vec<String> {
    static_values(param)
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// 路径参数交给 shell 原生文件补全。
fn is_path_param(node: &'static Node, param: &str) -> bool {
    param == "path"
        && (std::ptr::eq(node, &SKILL_INSTALL)
            || std::ptr::eq(node, &ALIAS_PATHS)
            || std::ptr::eq(node, &ALIAS_BASE)
            || std::ptr::eq(node, &CHECK)
            || std::ptr::eq(node, &HASH_STATUS)
            || std::ptr::eq(node, &HASH_LOCK)
            || std::ptr::eq(node, &HASH_UPDATE)
            || std::ptr::eq(node, &HASH_REMOVE)
            || std::ptr::eq(node, &HASH_VERIFY))
}

/// 参数类型的静态取值：`a | b` 拆枚举，`boolean` 给 true/false，其余类型不补。
fn static_values(param: &Param) -> Vec<&'static str> {
    if param.ty == "boolean" {
        return vec!["true", "false"];
    }
    if param.ty.contains(" | ") {
        return param.ty.split(" | ").map(str::trim).collect();
    }
    Vec::new()
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}
