//! 文件地址（`work@` / `alias@`）与文件对象方法的补全。

use crate::file;
use crate::model::PathLayout;
use crate::model::domain::split_method;
use crate::resolve;
use crate::resolve::validate_filename;

/// 文件地址候选：只在已经敲了 `@` 之后补该域里的文件名。
///
/// 没有 `@` 时不补域本身：顶层只列合并空间别名，域名由用户自己敲出来。
pub(crate) fn complete_address(partial: &str, layout: &PathLayout) -> Vec<String> {
    if !partial.contains('@') {
        return Vec::new();
    }
    complete_file_names(partial, layout)
}

/// 文件对象方法候选：`byk alias@ops.<method>`。
///
/// 只在当前词已经敲到 `@` 后的点之后才给，候选是完整首词
/// （`alias@ops.init`），因为 shell 会从 `@` 处开始替换。
pub(crate) fn complete_methods(partial: &str, _layout: &PathLayout) -> Vec<String> {
    let (file, Some(method)) = split_method(partial) else {
        return Vec::new();
    };
    let Some((_, stem)) = crate::model::domain::parse(file) else {
        return Vec::new();
    };
    if !validate_filename(stem) {
        return Vec::new();
    }
    file::complete::complete_verbs(method)
        .into_iter()
        .map(|verb| format!("{file}.{verb}"))
        .collect()
}

/// 补全 `domain@` 之后的文件名；候选回显用户已经敲的域前缀（`wor@` 给 `wor@build`）。
pub(crate) fn complete_file_names(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some((scope, rest)) = crate::model::domain::parse(partial) else {
        return Vec::new();
    };
    let typed = &partial[..partial.len() - rest.len()];

    let Some(dir) = layout.root_of(&scope) else {
        return Vec::new();
    };

    let mut candidates: Vec<String> = resolve::list_alias_files(&dir, &scope)
        .into_iter()
        .filter_map(|(key, _)| {
            let stem = key.strip_prefix(&scope.token())?;
            // 匿名 `.byk.json` 没有文件名；`work@` / `alias@` 本身不参与补全
            (!stem.is_empty()).then(|| format!("{}{}", typed, stem))
        })
        .filter(|candidate| candidate.starts_with(partial))
        .collect();
    candidates.sort();
    candidates.dedup();
    candidates
}
