//! 对象模式补全：`cli.*` / `alias.*` 的点路径，以及固定签名函数的枚举值。
//!
//! 第一词含 `.` 即进入对象模式（与 `Cli::parse_from` 的判定一致）。点路径只补当前节点
//! 的直接 children，不跨层；对象节点只补到名字本身（不加尾点、也不加空格），用户自己敲
//! `.` 再触发下一层补全。参数只补枚举/布尔值，不补 `name=`（命名参数留给后续按使用体验再加）。

use std::collections::{HashMap, HashSet};

use super::ResolvedCompletion;
use crate::object::params::{Param, split_named};
use crate::object::{Match, ROOTS, match_node, resolve_node};

/// 第一词是否走对象模式。
pub(super) fn is_object_mode(args: &[String]) -> bool {
    args.first().is_some_and(|word| word.contains('.'))
}

/// 对象模式的补全入口：`args` 是 byk 之后的全部词，最后一个是当前词（可能为空）。
pub(super) fn complete(args: &[String]) -> ResolvedCompletion {
    let Some(first) = args.first() else {
        return empty();
    };
    if args.len() == 1 {
        return path_completion(first);
    }

    // 第一词已经敲完：按对象路径找到函数，再补它的参数。
    let Some(node) = resolve_node(first) else {
        return empty();
    };
    let Some(callable) = &node.call else {
        return empty();
    };
    value_completion(callable.params, &args[1..])
}

fn empty() -> ResolvedCompletion {
    ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
        no_space: HashSet::new(),
    }
}

/// 点路径补全：当前词按最后一个 `.` 拆成父路径与当前段前缀。
fn path_completion(current: &str) -> ResolvedCompletion {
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

/// 固定签名函数的参数值补全：只补静态枚举与布尔，不补参数名。
///
/// 槽位模型与 `params::parse` 一致：命名参数先占槽，位置 token 按声明顺序填入未占用的槽。
fn value_completion(params: &'static [Param], words: &[String]) -> ResolvedCompletion {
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
        let candidates = static_values(&params[index])
            .into_iter()
            .filter(|value| value.starts_with(value_prefix))
            .map(|value| format!("{name}={value}"))
            .collect();
        return ResolvedCompletion {
            candidates,
            descriptions: HashMap::new(),
            no_space: HashSet::new(),
        };
    }

    // 当前词是位置值：先填掉已有位置 token，再取下一个未占用槽位的枚举值。
    let mut filled = named_used;
    for _ in positional_tokens {
        let Some(index) = filled.iter().position(|used| !used) else {
            return empty();
        };
        filled[index] = true;
    }
    let Some(next) = filled.iter().position(|used| !used) else {
        return empty();
    };
    let candidates = static_values(&params[next])
        .into_iter()
        .filter(|value| value.starts_with(current.as_str()))
        .map(str::to_string)
        .collect();
    ResolvedCompletion {
        candidates,
        descriptions: HashMap::new(),
        no_space: HashSet::new(),
    }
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
