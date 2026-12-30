//! 别名调用：合并空间按空格查找；文件作用域只在一个文件里查找。

use std::path::Path;

use crate::execution;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::resolve;
use crate::resolve::{GroupView, LookupFailure};

/// 在合并空间里查找并执行；落在分组时返回该分组。
///
/// 别名层不解释 `-h` / `--help`：它们是普通的寻址词，只有叶子之后的部分才是参数；
/// 分组信息只在裸执行落在分组上时显示。
pub fn run(tokens: &[String], layout: &PathLayout) -> CommandResult {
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
