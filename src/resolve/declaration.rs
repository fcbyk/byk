//! 读取目标文件里的 `$deps` 声明。
//!
//! 文档读取、链接跟随和变量展开属于 `resolve`；`deps` 只接收解析结果。

use std::path::{Path, PathBuf};

use crate::deps::{Declaration, parse_deps};
use crate::model::PathLayout;

use super::{Diagnostic, Level, VarTable, follow_link, load_document};

/// 读取目标文件里的 `$deps` 声明；`None` 表示没有该字段。
///
/// 返回 `(最终文档路径, 声明)`——链接文件没有自己的依赖，调用方按这个路径定位
/// 依赖目录。只做配置读取：跟随 link、展开变量、解析声明；不涉及安装或状态。
pub(crate) fn load_declaration(
    target: &Path,
    vars: &VarTable,
    layout: &PathLayout,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(PathBuf, Option<Declaration>), String> {
    let (link_data, link_path) = load_document(target, vars, layout, target, diagnostics)
        .map_err(|_| first_error(diagnostics))?;
    let (data, doc_path) = follow_link(link_data, &link_path, vars, layout, diagnostics)
        .ok_or_else(|| first_error(diagnostics))?;
    let Some(value) = data.get("$deps") else {
        return Ok((doc_path, None));
    };
    let mut declaration = parse_deps(value)?;
    // 相对 src 一律以文档自己的目录为基准；这个值只存在于内存里
    declaration.doc_dir = doc_path.parent().map(Path::to_path_buf);
    Ok((doc_path, Some(declaration)))
}

fn first_error(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .find(|item| item.level == Level::Error)
        .map(|item| item.message.clone())
        .unwrap_or_else(|| "cannot load the alias file".to_string())
}
