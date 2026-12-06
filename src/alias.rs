//! 别名调用：合并空间按空格查找；`--scope` 时只在一个文件里查找。

use crate::execution;
use crate::model::PathLayout;
use crate::resolve;
use crate::resolve::{GroupView, LookupFailure};

/// 一次别名调用的结果：已执行，或停在分组上交给调用方渲染。
pub enum RunOutcome {
    Done,
    Group(GroupView),
}

/// 在合并空间里查找并执行；落在分组时返回该分组。
pub fn run(tokens: &[String], layout: &PathLayout) -> Result<RunOutcome, i32> {
    if let Some(group) = group_help(tokens, layout) {
        return Ok(RunOutcome::Group(group));
    }
    match resolve::lookup(layout, tokens) {
        Ok(hit) => finish(hit),
        Err(LookupFailure::AliasNotFound { key, suggestions }) => {
            // 合并空间里停在分组同样以 AliasNotFound 收尾：命中分组则列子别名。
            match resolve::lookup_group(layout, tokens) {
                Some(group) => Ok(RunOutcome::Group(group)),
                None => Err(report(LookupFailure::AliasNotFound { key, suggestions })),
            }
        }
        Err(LookupFailure::Group { path, children }) => {
            Ok(RunOutcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(report(failure)),
    }
}

/// 只在 `file_key` 这一个文件里查找并执行；空路径落在文件根。
pub fn run_scoped(
    file_key: &str,
    tokens: &[String],
    layout: &PathLayout,
) -> Result<RunOutcome, i32> {
    if let Some(group) = scoped_group_help(file_key, tokens, layout) {
        return Ok(RunOutcome::Group(group));
    }
    match resolve::lookup_scoped(layout, file_key, tokens) {
        Ok(hit) => finish(hit),
        Err(LookupFailure::Group { path, children }) => {
            Ok(RunOutcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(report(failure)),
    }
}

fn finish(hit: resolve::LookupMatch) -> Result<RunOutcome, i32> {
    execution::execute_alias(&hit.resolved, &hit.remaining, &hit.display_source);
    Ok(RunOutcome::Done)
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
fn scoped_group_help(file_key: &str, tokens: &[String], layout: &PathLayout) -> Option<GroupView> {
    let (last, prefix) = tokens.split_last()?;
    if !matches!(last.as_str(), "-h" | "--help") {
        return None;
    }
    match resolve::lookup_scoped(layout, file_key, prefix) {
        Err(LookupFailure::Group { path, children }) => Some(GroupView { path, children }),
        _ => None,
    }
}

/// 输出查找失败原因，返回退出码 1。
fn report(failure: LookupFailure) -> i32 {
    eprintln!("{}", failure.message());
    1
}
