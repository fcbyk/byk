//! 文件地址（`work@`）的补全。

use crate::model::{PathLayout, Scope, parse_domain};
use crate::resolve;

/// 文件地址候选：只补到 `@` 为止（`work@`），`@` 之后补文件名。
pub(crate) fn complete_address(partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial.contains('@') {
        return complete_file_names(partial, layout);
    }

    let tokens = vec![Scope::Work.token()];
    tokens
        .into_iter()
        .filter(|token| token.starts_with(partial))
        .collect()
}

/// 补全 `work@` 之后的文件名；候选回显用户已经敲的域前缀（`wor@` 给 `wor@build`）。
pub(crate) fn complete_file_names(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = parse_domain(partial) else {
        return Vec::new();
    };
    let typed = &partial[..partial.len() - rest.len()];
    let dir = layout.work_dir();

    let mut candidates: Vec<String> = resolve::list_alias_files(dir, &scope)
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
