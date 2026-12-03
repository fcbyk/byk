//! 别名调用：点号精确语法优先，否则沿合并命名空间按空格段查找。

use crate::execution;
use crate::model::PathLayout;
use crate::resolve;
use crate::resolve::{GroupView, LookupFailure};

/// 一次别名调用的结果：已执行，或停在分组上交给调用方渲染。
pub enum RunOutcome {
    Done,
    Group(GroupView),
}

/// 查找并执行；落在分组时返回该分组，参数多余时直接报错。
pub fn run(tokens: &[String], layout: &PathLayout) -> Result<RunOutcome, i32> {
    if let Some(group) = group_help(tokens, layout) {
        return Ok(RunOutcome::Group(group));
    }
    match resolve::lookup(layout, tokens) {
        Ok(hit) => {
            execution::execute_alias(&hit.resolved, &hit.remaining, &hit.display_source);
            Ok(RunOutcome::Done)
        }
        Err(LookupFailure::AliasNotFound { key, suggestions }) => {
            // 合并空间里停在分组同样以 AliasNotFound 收尾：命中分组则列子别名。
            match resolve::lookup_group(layout, tokens) {
                Some(group) => Ok(RunOutcome::Group(group)),
                None => Err(report(LookupFailure::AliasNotFound { key, suggestions })),
            }
        }
        Err(LookupFailure::Group { path, children }) => {
            if tokens.len() > 1 {
                eprintln!("Alias group is not executable: {}", path);
                return Err(1);
            }
            Ok(RunOutcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(report(failure)),
    }
}

/// `byk <group> -h` / `--help`：把末尾帮助开关去掉后再看落点，是分组就显示子别名。
fn group_help(tokens: &[String], layout: &PathLayout) -> Option<GroupView> {
    let (last, prefix) = tokens.split_last()?;
    if prefix.is_empty() || !matches!(last.as_str(), "-h" | "--help") {
        return None;
    }
    match resolve::lookup(layout, prefix) {
        Err(LookupFailure::Group { path, children }) => Some(GroupView { path, children }),
        Err(LookupFailure::AliasNotFound { .. }) => resolve::lookup_group(layout, prefix),
        _ => None,
    }
}

/// 输出查找失败原因，返回退出码 1。
fn report(failure: LookupFailure) -> i32 {
    match failure {
        LookupFailure::FileNotFound { file_key } => {
            eprintln!("Alias file not found: {}", file_key);
        }
        LookupFailure::FileUnavailable { file_key, reason } => {
            eprintln!("Alias file cannot be loaded: {}", file_key);
            eprintln!("  {}", reason);
            eprintln!("Run `byk --check` for details.");
        }
        LookupFailure::ReservedField {
            file_key,
            alias_key,
        } => {
            eprintln!(
                "Not an alias (reserved $ field): {}.{}",
                file_key, alias_key
            );
        }
        LookupFailure::KeyNotFound {
            file_key,
            alias_key,
        } => {
            eprintln!("Alias key not found in file {}: {}", file_key, alias_key);
        }
        LookupFailure::AliasNotFound { key, suggestions } => {
            let prefix = if key.starts_with('-') {
                "Unrecognized command, alias, or option"
            } else {
                "Unrecognized command or alias"
            };
            if suggestions.is_empty() {
                eprintln!("{}: {}", prefix, key);
            } else {
                eprintln!(
                    "{}: {}\nDid you mean:\n  {}",
                    prefix,
                    key,
                    suggestions.join("\n  ")
                );
            }
        }
        LookupFailure::AliasAmbiguous { path, sources } => {
            eprintln!(
                "Alias {:?} exists in multiple files. Use a qualified form:",
                path
            );
            for source in sources {
                eprintln!("  {}.{}", source, path);
            }
        }
        LookupFailure::Group { .. } => unreachable!("group is handled before report"),
    }
    1
}
