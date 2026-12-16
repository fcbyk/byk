//! 目录与别名文件的枚举：`paths` 报告、`path` 取值与 `file` 清单共用这一份。
//!
//! 文本与 JSON 的差别只在渲染：`--paths` 曾经自己另走一条枚举，结果是文本多了
//! `Config:` 一行而 JSON 里没有 `config` 字段。这里一份数据、两个渲染器。

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use colored::Colorize;
use serde::Serialize;

use crate::i18n::{tr, trf};
use crate::model::{PathLayout, Scope};
use crate::resolve;
use crate::utils::path::canonical;

use super::requests::PATH_NAMES;

/// 文件分组之间的分隔线；不带标题，域靠 key 的 `<域名>@` 前缀区分。
const SEPARATOR: &str = "---------------------------";

/// 单个别名文件的位置信息：`print file` 的返回体。
#[derive(Serialize)]
pub(crate) struct AliasFileInfo {
    pub(crate) key: String,
    pub(crate) scope: String,
    pub(crate) path: PathBuf,
    pub(crate) dir: PathBuf,
}

/// 只按文件名枚举每个域与本地目录；不解析内容，坏文件与链接文件照样列出。
/// 先域后本地，各自按 key 排序。
pub(crate) fn alias_files(layout: &PathLayout, workdir: &Path) -> Vec<AliasFileInfo> {
    let mut files = Vec::new();
    for domain in layout.domains().iter() {
        let scope = Scope::Named(domain.name.clone());
        for (key, path) in resolve::list_alias_files(&domain.root, &scope) {
            files.push(alias_file_info(key, scope.as_str(), path));
        }
    }
    for (key, path) in resolve::list_alias_files(workdir, &Scope::Work) {
        files.push(alias_file_info(key, Scope::Work.as_str(), path));
    }
    files
}

pub(crate) fn alias_file_info(key: String, scope: &str, path: PathBuf) -> AliasFileInfo {
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    AliasFileInfo {
        key,
        scope: scope.to_string(),
        path,
        dir,
    }
}

/// `aliasFiles` 只要文件清单：同一目录兼作两种作用域时只保留先出现的默认域路径。
///
/// `file --list` 不去重 —— `work@` / `alias@` 是两个不同的地址身份。
fn alias_file_paths(layout: &PathLayout, workdir: &Path) -> Vec<PathBuf> {
    let mut seen: HashSet<(PathBuf, OsString)> = HashSet::new();
    alias_files(layout, workdir)
        .into_iter()
        .map(|file| file.path)
        .filter(|path| {
            // 目录身份用规范化路径比较，HOME 本身是符号链接时两种拼写也能认出来；
            // 文件名保持原样，两个不同的链接仍算两个文件。
            let identity = (
                path.parent().map(canonical).unwrap_or_default(),
                path.file_name()
                    .map(|name| name.to_os_string())
                    .unwrap_or_default(),
            );
            seen.insert(identity)
        })
        .collect()
}

pub(crate) fn current_workdir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// `paths` 的返回体：byk 实际使用的目录与本次扫描到的别名文件。
#[derive(Serialize)]
pub(crate) struct PathsResponse {
    pub(crate) root: PathBuf,
    pub(crate) alias: PathBuf,
    pub(crate) config: PathBuf,
    pub(crate) workdir: PathBuf,
    /// 每个文件域（含默认域）与本地目录下的别名文件绝对路径，先域后本地，各自按 key 排序；
    /// 同一目录兼作两种作用域时只出现一次。需要 key / scope / dir 时用 `file --list`。
    #[serde(rename = "aliasFiles")]
    pub(crate) alias_files: Vec<PathBuf>,
}

pub(crate) fn paths(layout: &PathLayout) -> PathsResponse {
    let workdir = current_workdir();
    PathsResponse {
        root: layout.root_dir.clone(),
        alias: layout.alias_dir(),
        config: layout.config_path(),
        alias_files: alias_file_paths(layout, &workdir),
        workdir,
    }
}

/// 目录的文本形态：标签 + 路径，前后各一空行，与别名文件分组连成一段。
pub(crate) fn render_paths(layout: &PathLayout, response: &PathsResponse) -> String {
    let mut output = String::from("\n");
    output.push_str(&format!(
        "{}: {}\n",
        tr!("CLI Home", "CLI 主目录").yellow(),
        response.root.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Alias", "别名").yellow(),
        response.alias.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Config", "配置").yellow(),
        response.config.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Workdir", "工作目录").yellow(),
        response.workdir.display()
    ));

    for group in group_by_scope(&alias_files(layout, &response.workdir)) {
        render_files(&group, &mut output);
    }

    output.push('\n');
    output
}

/// 按作用域切段：枚举顺序已是先域后本地，相邻同 scope 即为原来的一组。
fn group_by_scope(files: &[AliasFileInfo]) -> Vec<Vec<&AliasFileInfo>> {
    let mut groups: Vec<Vec<&AliasFileInfo>> = Vec::new();
    for file in files {
        match groups.last_mut() {
            Some(group) if group.first().is_some_and(|f| f.scope == file.scope) => {
                group.push(file);
            }
            _ => groups.push(vec![file]),
        }
    }
    groups
}

/// 追加一组文件；空组直接跳过，避免没有文件时留下孤立的分隔线。
fn render_files(group: &[&AliasFileInfo], output: &mut String) {
    if group.is_empty() {
        return;
    }

    output.push_str(&format!("{}\n", SEPARATOR.dimmed()));
    for file in group {
        output.push_str(&format!("{}: {}\n", file.key.yellow(), file.path.display()));
    }
}

/// `paths <name>` 的取值：与 JSON 字段一一对应。
pub(crate) fn path_value(name: &str, layout: &PathLayout) -> Option<PathBuf> {
    match name {
        "root" => Some(layout.root_dir.clone()),
        "alias" => Some(layout.alias_dir()),
        "workdir" => Some(current_workdir()),
        "config" => Some(layout.config_path()),
        _ => None,
    }
}

/// `paths <name>` 的报错：把可选值列全，别让人去翻帮助页。
pub(crate) fn unknown_path_name(name: &str) -> String {
    trf!(
        "unknown name {:?} (expected one of: {})",
        "未知名称 {:?}（可选：{}）",
        name,
        PATH_NAMES.join(", ")
    )
}
