//! 别名解析结果的 JSON 渲染，供 `cli.alias.resolve` / `cli.alias.legacyResolve` 共用。
//!
//! 只读：从不运行别名、从不写磁盘。解析结果始终以 JSON 输出。

use std::path::PathBuf;

use serde::Serialize;

use crate::execution;
use crate::model::Mode;
use crate::resolve;
use crate::utils::json;

/// 别名解析后的完整信息，供编辑器/插件直接执行。
#[derive(Serialize)]
struct ResolveResponse {
    key: String,
    source: String,
    #[serde(rename = "sourcePath")]
    source_path: Option<PathBuf>,
    /// 顺序执行别名为 `None`，不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    /// 直接执行别名的 argv；shell 别名与顺序执行别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    argv: Option<Vec<String>>,
    /// 顺序执行别名的目标别名路径列表；其他别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    sequence: Option<Vec<String>>,
    cwd: PathBuf,
    paths: Vec<String>,
    /// `normal` / `interactive` / `silent`
    mode: &'static str,
    interactive: bool,
    description: Option<String>,
}

/// 把一次命中的解析结果渲染成 JSON；`cli.alias.resolve` 与 `legacyResolve` 共用同一份契约。
pub(crate) fn response_json(hit: &resolve::LookupMatch) -> Result<String, String> {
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

    json::pretty_line(&response)
}
