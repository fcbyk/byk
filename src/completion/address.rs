//! 文件地址（`work@` / `alias@`）与文件对象方法的补全。

use crate::builtin;
use crate::builtin::file::spec::split_method;
use crate::model::{PathLayout, Scope};
use crate::resolve;
use crate::resolve::validate_filename;

/// 文件地址候选：只补到 `@` 为止（`work@` / `alias@`），`@` 之后补文件名。
pub(crate) fn complete_address(partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial.contains('@') {
        return complete_file_names(partial, layout);
    }

    let mut tokens = vec![Scope::Work.token()];
    tokens.extend(layout.domains().names().map(|name| format!("{}@", name)));
    tokens.retain(|token| token.starts_with(partial));
    tokens
}

/// 文件对象方法候选：`byk alias@ops.<method>`。
///
/// 只在当前词已经敲到 `@` 后的点之后才给，候选是完整首词
/// （`alias@ops.init`），因为 shell 会从 `@` 处开始替换。
pub(crate) fn complete_methods(partial: &str, layout: &PathLayout) -> Vec<String> {
    let (file, Some(method)) = split_method(partial) else {
        return Vec::new();
    };
    let Some((_, stem)) = layout.domains().parse(file) else {
        return Vec::new();
    };
    if !validate_filename(stem) {
        return Vec::new();
    }
    builtin::file::complete::complete_verbs(method)
        .into_iter()
        .map(|verb| format!("{file}.{verb}"))
        .collect()
}

/// 补全 `domain@` 之后的文件名；候选回显用户已经敲的域前缀（`wor@` 给 `wor@build`）。
pub(crate) fn complete_file_names(partial: &str, layout: &PathLayout) -> Vec<String> {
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
