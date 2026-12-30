//! 别名调用：合并空间按空格查找；文件作用域只在一个文件里查找。

use std::path::Path;

use crate::execution;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::resolve;
use crate::resolve::{GroupView, LookupFailure};

/// 在合并空间里查找并执行；落在分组时返回该分组。
pub fn run(tokens: &[String], layout: &PathLayout) -> CommandResult {
    if let Some(group) = group_help(tokens, layout) {
        return Ok(Outcome::Group(group));
    }
    match resolve::lookup(layout, tokens) {
        Ok(hit) => finish(hit),
        Err(LookupFailure::AliasNotFound { key, suggestions }) => {
            // 合并空间里停在分组同样以 AliasNotFound 收尾：命中分组则列子别名。
            match resolve::lookup_group(layout, tokens) {
                Some(group) => Ok(Outcome::Group(group)),
                None => Err(LookupFailure::AliasNotFound { key, suggestions }.message()),
            }
        }
        Err(LookupFailure::Group { path, children }) => {
            Ok(Outcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(failure.message()),
    }
}

/// 只在目标文件里查找并执行；空路径落在文件根。`entry` 是命令行里的入口写法。
pub fn run_file_path(
    path: &Path,
    tokens: &[String],
    layout: &PathLayout,
    entry: &str,
) -> CommandResult {
    if let Some(group) = scoped_group_help(path, tokens, layout, entry) {
        return Ok(Outcome::Group(group));
    }
    match resolve::lookup_file_path(layout, path, tokens, entry) {
        Ok(hit) => finish(hit),
        Err(LookupFailure::Group { path, children }) => {
            Ok(Outcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(failure.message()),
    }
}

fn finish(hit: resolve::LookupMatch) -> CommandResult {
    execution::execute_alias(&hit.resolved, &hit.remaining, &hit.key);
    Ok(Outcome::Done)
}

/// `byk <group> -h` / `--help`：把末尾帮助开关去掉后再看落点，是分组就显示子别名。
fn group_help(tokens: &[String], layout: &PathLayout) -> Option<GroupView> {
    let (last, prefix) = tokens.split_last()?;
    if prefix.is_empty() || !matches!(last.as_str(), "-h" | "--help") {
        return None;
    }
    match resolve::lookup(layout, prefix) {
        Err(LookupFailure::AliasNotFound { .. }) => resolve::lookup_group(layout, prefix),
        _ => None,
    }
}

/// 同一套帮助开关，落点换成目标文件；空路径时列文件根。
fn scoped_group_help(
    path: &Path,
    tokens: &[String],
    layout: &PathLayout,
    entry: &str,
) -> Option<GroupView> {
    let (last, prefix) = tokens.split_last()?;
    if !matches!(last.as_str(), "-h" | "--help") {
        return None;
    }
    match resolve::lookup_file_path(layout, path, prefix, entry) {
        Err(LookupFailure::Group { path, children }) => Some(GroupView { path, children }),
        _ => None,
    }
}
