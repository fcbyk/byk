//! 文件地址（`work@` / `alias@`）的补全。

use crate::file::scope::{Scope, source_of};
use crate::model::PathLayout;
use crate::resolve;

/// 文件地址候选：只补到 `@` 为止（`work@` / `alias@`），`@` 之后补文件名。
pub(crate) fn complete_address(partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial.contains('@') {
        return complete_file_names(partial, layout);
    }

    let mut tokens: Vec<String> = Scope::ALL.iter().map(|scope| scope.token()).collect();
    tokens.retain(|token| token.starts_with(partial));
    tokens
}

/// 补全 `domain@` 之后的文件名；候选回显用户已经敲的域前缀（`wor@` 给 `wor@build`）。
pub(crate) fn complete_file_names(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = Scope::parse(partial) else {
        return Vec::new();
    };
    let typed = &partial[..partial.len() - rest.len()];

    let Some(source) = source_of(layout, &scope) else {
        return Vec::new();
    };

    let Ok((_, paths)) = resolve::list_alias_paths(&source.dir) else {
        return Vec::new();
    };
    let mut candidates: Vec<String> = paths
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let stem = name.strip_suffix(".byk.json")?;
            Some(format!("{}{}", typed, stem))
        })
        .filter(|candidate| candidate.starts_with(partial))
        .collect();
    candidates.sort();
    candidates.dedup();
    candidates
}
