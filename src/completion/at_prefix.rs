//! 作用域前缀（`work@` / `alias@`）的补全。

use crate::model::PathLayout;
use crate::resolve;

/// 补全 `work@` / `alias@` 之后的文件名。
///
/// 候选回显用户已经敲的前缀（`wor@` 给 `wor@build`），否则光标处的词会被换成完整写法。
pub(crate) fn complete_at_prefix(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = layout.domains().parse(partial) else {
        return Vec::new();
    };
    let typed = &partial[..partial.len() - rest.len()];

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
