//! 别名调用：合并空间按空格查找；`--scope` 时只在一个文件里查找。
//! `--only-resolve` 走同一条查找路径，只是把结果写成 JSON 而不是执行。

use serde::Serialize;

use crate::execution;
use crate::i18n::tr;
use crate::model::{Mode, PathLayout};
use crate::outcome::{CommandResult, Outcome};
use crate::resolve;
use crate::resolve::{GroupView, LookupFailure};
use crate::utils::io::write_stdout;
use crate::utils::json;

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

/// 只在 `file_key` 这一个文件里查找并执行；空路径落在文件根。
pub fn run_scoped(file_key: &str, tokens: &[String], layout: &PathLayout) -> CommandResult {
    if let Some(group) = scoped_group_help(file_key, tokens, layout) {
        return Ok(Outcome::Group(group));
    }
    match resolve::lookup_scoped(layout, file_key, tokens) {
        Ok(hit) => finish(hit),
        Err(LookupFailure::Group { path, children }) => {
            Ok(Outcome::Group(GroupView { path, children }))
        }
        Err(failure) => Err(failure.message()),
    }
}

/// `--only-resolve`：只读地解析别名并输出 JSON，不执行、不写磁盘。
///
/// 查找规则与执行一致：合并空间或 `--scope` 指定的单个文件，空格逐词下钻。
pub fn run_only_resolve(
    file_key: Option<&str>,
    tokens: &[String],
    layout: &PathLayout,
) -> CommandResult {
    if tokens.is_empty() {
        return Err(tr!("missing <key>", "缺少 <键>").to_string());
    }
    let hit = match file_key {
        Some(file_key) => resolve::lookup_scoped(layout, file_key, tokens),
        None => resolve::lookup(layout, tokens),
    };
    let hit = match hit {
        Ok(hit) => hit,
        Err(failure) => return Err(failure.message()),
    };

    let rc: execution::ResolvedCommand = execution::prepare(&hit.resolved, &hit.remaining);
    let response = ResolveResponse {
        key: hit.key.clone(),
        source: hit.resolved.source.clone(),
        source_path: hit.resolved.source_path.clone(),
        command: rc.command,
        argv: rc.argv,
        sequence: rc.sequence,
        cwd: rc.cwd,
        paths: rc.paths,
        mode: rc.mode.as_str(),
        interactive: rc.mode == Mode::Interactive,
        description: rc.description,
    };

    write_stdout(json::pretty_line(&response)?.as_bytes())?;
    Ok(Outcome::Done)
}

/// 别名解析后的完整信息，供编辑器/插件直接执行。
#[derive(Serialize)]
struct ResolveResponse {
    key: String,
    source: String,
    #[serde(rename = "sourcePath")]
    source_path: Option<std::path::PathBuf>,
    /// 顺序执行别名为 `None`，不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    /// 直接执行别名的 argv；shell 别名与顺序执行别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    argv: Option<Vec<String>>,
    /// 顺序执行别名的目标别名路径列表；其他别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    sequence: Option<Vec<String>>,
    cwd: std::path::PathBuf,
    paths: Vec<String>,
    /// `normal` / `interactive` / `silent`
    mode: &'static str,
    interactive: bool,
    description: Option<String>,
}

fn finish(hit: resolve::LookupMatch) -> CommandResult {
    execution::execute_alias(&hit.resolved, &hit.remaining, &hit.display_source);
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
