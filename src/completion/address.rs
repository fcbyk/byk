//! `--scope` 取值的补全：当前目录里的别名文件 key。

use crate::model::PathLayout;
use crate::resolve;

/// 补全 `--scope` 的文件 key：`hello`，匿名文件是 `.`。
pub(crate) fn complete_file_keys(partial: &str, layout: &PathLayout) -> Vec<String> {
    let mut candidates: Vec<String> = resolve::list_alias_files(layout.work_dir())
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| key.starts_with(partial))
        .collect();
    candidates.sort();
    candidates.dedup();
    candidates
}
