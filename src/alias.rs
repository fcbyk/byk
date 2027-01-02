//! 别名调用：合并空间按空格查找；首词是文件地址时只在一个文件里查找。

use crate::execution;
use crate::model::{Command, Mode, PathLayout, ResolvedAlias};
use crate::outcome::{CommandResult, Outcome};
use crate::resolve;
use crate::resolve::{GroupView, LookupFailure};

/// 在合并空间里查找并执行；落在分组时返回该分组。
pub fn run(tokens: &[String], layout: &PathLayout) -> CommandResult {
    if let Some(group) = group_help(tokens, layout) {
        return Ok(Outcome::Group(group));
    }
    match resolve::lookup(layout, tokens) {
        Ok(hit) => finish(hit, layout),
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

/// 只在 `file_key` 这一个文件里查找并执行；空路径落在文件根。
pub fn run_scoped(file_key: &str, tokens: &[String], layout: &PathLayout) -> CommandResult {
    if let Some(group) = scoped_group_help(file_key, tokens, layout) {
        return Ok(Outcome::Group(group));
    }
    match resolve::lookup_scoped(layout, file_key, tokens) {
        Ok(hit) => finish(hit, layout),
        Err(LookupFailure::Group { path, children }) => {
            Ok(Outcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(failure.message()),
    }
}

fn finish(hit: resolve::LookupMatch, layout: &PathLayout) -> CommandResult {
    let steps = sequence_steps(&hit.resolved, layout);
    execution::execute_alias(&hit.resolved, &hit.remaining, &hit.display_source, &steps);
    Ok(Outcome::Done)
}

/// 顺序别名进入执行层前先把每个目标解析成命令；执行层不反向依赖 `resolve`。
///
/// 只有交互确认（含不可信文件强制交互）会逐行显示命令，其余模式只需要路径列表。
fn sequence_steps(resolved: &ResolvedAlias, layout: &PathLayout) -> Vec<execution::SequenceStep> {
    let Command::Sequence(paths) = &resolved.definition.command else {
        return Vec::new();
    };
    if !resolved.untrusted && resolved.definition.mode != Mode::Interactive {
        return Vec::new();
    }
    paths
        .iter()
        .map(|path| {
            let tokens: Vec<String> = path.split('.').map(str::to_string).collect();
            let command = resolve::lookup_scoped(layout, &resolved.source, &tokens)
                .ok()
                .map(|hit| hit.resolved.definition.command);
            execution::SequenceStep {
                path: path.clone(),
                command,
            }
        })
        .collect()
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
