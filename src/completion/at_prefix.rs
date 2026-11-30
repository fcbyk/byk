//! 作用域前缀（`work@` / `alias@` / `special@`）的补全与 key 收集。

use crate::model::{PathLayout, Scope, build_file_key};
use crate::resolve;

/// 补全 `work@` / `alias@` / `special@`：先补文件 key，输入点号后补该文件内的别名路径。
///
/// 候选回显用户已经敲的前缀（`wor@` 给 `wor@build`），否则光标处的词会被换成完整写法。
pub(crate) fn complete_at_prefix(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = layout.domains().parse(partial) else {
        return Vec::new();
    };
    let typed = &partial[..partial.len() - rest.len()];

    // `special@` 的候选来自注册表，不来自磁盘，也没有点号子路径
    if scope == Scope::Special {
        return crate::filecmd::special::names()
            .filter(|name| name.starts_with(rest))
            .map(|name| format!("{}{}", typed, name))
            .collect();
    }

    // 点号之后只解析目标文件，不扫描其余文件
    if let Some(dot_idx) = rest.find('.') {
        let stem = &rest[..dot_idx];
        let key_partial = &rest[dot_idx + 1..];
        let file_key = build_file_key(stem, &scope);

        let Ok(file) = resolve::load_file_by_key(layout, &file_key) else {
            return Vec::new();
        };
        return collect_object_keys(&file.aliases, "")
            .into_iter()
            .filter(|key| key.starts_with(key_partial))
            .map(|key| format!("{}{}.{}", typed, stem, key))
            .collect();
    }

    let Some(dir) = layout.root_of(&scope) else {
        return Vec::new();
    };

    let mut candidates: Vec<String> = resolve::list_alias_files(&dir, &scope)
        .into_iter()
        .filter_map(|(key, _)| {
            key.strip_prefix(&scope.token())
                .map(|stem| format!("{}{}", typed, stem))
        })
        .filter(|candidate| candidate.starts_with(partial))
        .collect();
    candidates.sort();
    candidates.dedup();
    candidates
}

/// 递归收集可补全的 key 路径；`$` 前缀的系统字段跳过。
pub(crate) fn collect_object_keys(
    obj: &serde_json::Map<String, serde_json::Value>,
    prefix: &str,
) -> Vec<String> {
    let mut result = Vec::new();
    for (key, val) in obj {
        if key.starts_with('$') {
            continue;
        }
        let full = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{}.{}", prefix, key)
        };
        match val {
            serde_json::Value::Object(inner) => {
                result.push(full.clone());
                result.extend(collect_object_keys(inner, &full));
            }
            _ => result.push(full),
        }
    }
    result
}
