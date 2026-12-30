//! 文件解析与环境构造：按路径加载别名文件，并在单文件作用域里下钻。

use std::io;
use std::path::{Path, PathBuf};

use super::file_path::{FilePathError, FilePathTarget, resolve_file_path};
use super::scan::load_alias_file_at_path;
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::model::{AliasFile, MergedConfig, ResolvedAlias};
use crate::resolve::{Diagnostic, Level, build_builtin_table, validate_filename};

/// 建议最多给这么多条，再多就是噪声。
const MAX_SUGGESTIONS: usize = 5;

/// 文件作用域查找结果。
pub enum ScopedLookup {
    Found {
        resolved: ResolvedAlias,
        /// 命中的别名路径，点连接；不包含文件标签与参数。
        key: String,
        remaining: Vec<String>,
    },
    /// 命中的是分组：不执行，交给终端列子别名。
    Group {
        /// 用法行里的入口与路径，形如 `ref.ops deploy` / `alias.run <路径> deploy`。
        path: String,
        children: MergedConfig,
    },
    FileNotFound,
    /// 文件存在，但读取、解析或链接目标加载失败。
    FileUnavailable {
        reason: String,
    },
    /// `path` 只有文件内的段，文件标签由调用方补。
    NotFound {
        path: String,
        suggestions: Vec<String>,
    },
    /// 保留元数据字段不能作为路径段寻址。
    Reserved {
        path: String,
    },
}

/// 目标文件加载失败的原因。
pub enum LoadFailure {
    NotFound,
    Failed(String),
}

/// 按实际路径加载任意别名文件；展示/来源标签取文件路径（家目录缩成 `~`）。
pub fn load_file_at_path(layout: &PathLayout, path: &Path) -> Result<AliasFile, LoadFailure> {
    inspect_file(path)?;
    let valid_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".byk.json"))
        .is_some_and(validate_filename);
    if !valid_name {
        return Err(LoadFailure::Failed(trf!(
            "not an alias file: {} (expected <name>.byk.json)",
            "不是别名文件：{}（应为 <name>.byk.json）",
            path.display()
        )));
    }
    let vars = builtin_vars(layout);
    let mut diagnostics = Vec::new();
    let file = load_alias_file_at_path(path, &vars, &mut diagnostics);
    finish_load(file, diagnostics)
}

fn builtin_vars(layout: &PathLayout) -> crate::resolve::VarTable {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    build_builtin_table(&layout.root_dir, &cwd)
}

fn finish_load(
    file: Option<AliasFile>,
    diagnostics: Vec<Diagnostic>,
) -> Result<AliasFile, LoadFailure> {
    match file {
        Some(file) => Ok(file),
        None => Err(LoadFailure::Failed(failure_reason(&diagnostics))),
    }
}

fn inspect_file(path: &Path) -> Result<(), LoadFailure> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadFailure::NotFound),
        Err(e) => {
            return Err(LoadFailure::Failed(trf!(
                "cannot inspect {}: {}",
                "无法检查 {}：{}",
                path.display(),
                e
            )));
        }
    };

    if metadata.file_type().is_symlink() {
        match std::fs::metadata(path) {
            Ok(target) if target.is_file() => {}
            Ok(_) => {
                return Err(LoadFailure::Failed(trf!(
                    "symlink target is not a regular file: {}",
                    "符号链接目标不是普通文件：{}",
                    path.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let target = std::fs::read_link(path)
                    .map(|target| target.display().to_string())
                    .unwrap_or_else(|_| "unknown".to_string());
                return Err(LoadFailure::Failed(trf!(
                    "broken symlink: target does not exist: {}",
                    "断开的符号链接：目标不存在：{}",
                    target
                )));
            }
            Err(e) => {
                return Err(LoadFailure::Failed(trf!(
                    "cannot read symlink target: {}",
                    "无法读取符号链接目标：{}",
                    e
                )));
            }
        }
    } else if !metadata.is_file() {
        return Err(LoadFailure::Failed(trf!(
            "not a regular file: {}",
            "不是普通文件：{}",
            path.display()
        )));
    }
    Ok(())
}

/// 按实际路径在单个文件里查找别名；标签取文件路径，入口写法由调用方传入
/// （`alias.run <路径>` / `ref.<name>` / `alias.anon`），用于分组用法行与建议。
pub fn resolve_file_at_path(
    layout: &PathLayout,
    path: &Path,
    tokens: &[String],
    entry: &str,
) -> ScopedLookup {
    match load_file_at_path(layout, path) {
        Ok(file) => resolve_loaded(&file, entry, tokens),
        Err(LoadFailure::NotFound) => ScopedLookup::FileNotFound,
        Err(LoadFailure::Failed(reason)) => ScopedLookup::FileUnavailable { reason },
    }
}

fn resolve_loaded(file: &AliasFile, entry: &str, tokens: &[String]) -> ScopedLookup {
    match resolve_file_path(file, tokens) {
        Ok(FilePathTarget::Leaf {
            resolved,
            key,
            remaining,
        }) => ScopedLookup::Found {
            resolved,
            key,
            remaining,
        },
        Ok(FilePathTarget::Group { path, children }) => ScopedLookup::Group {
            path: usage_path(entry, &path),
            children,
        },
        Err(FilePathError::NotFound { path, siblings }) => ScopedLookup::NotFound {
            suggestions: suggestions(entry, &path, siblings),
            path: path.join(" "),
        },
        Err(FilePathError::Reserved { path }) => ScopedLookup::Reserved {
            path: path.join(" "),
        },
        Err(FilePathError::Invalid) => ScopedLookup::NotFound {
            path: tokens.join(" "),
            suggestions: Vec::new(),
        },
    }
}

/// 分组页的用法行：`ref.ops deploy` / `alias.run <路径> deploy`；空路径时只剩入口本身。
fn usage_path(entry: &str, segments: &[String]) -> String {
    if segments.is_empty() {
        entry.to_string()
    } else {
        format!("{entry} {}", segments.join(" "))
    }
}

/// 同一层里能替换最后一段的 key，按共同前缀排序，一个字符都不共的丢掉。
fn suggestions(entry: &str, path: &[String], siblings: Vec<String>) -> Vec<String> {
    let missing = path.last().map(String::as_str).unwrap_or_default();
    let parent = &path[..path.len().saturating_sub(1)];

    let mut scored: Vec<(usize, String)> = siblings
        .into_iter()
        .map(|sibling| (common_prefix(missing, &sibling), sibling))
        .filter(|(score, _)| *score > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.truncate(MAX_SUGGESTIONS);

    scored
        .into_iter()
        .map(|(_, sibling)| {
            let mut segments = parent.to_vec();
            segments.push(sibling);
            format!("{} {}", entry, segments.join(" "))
        })
        .collect()
}

fn common_prefix(left: &str, right: &str) -> usize {
    left.chars()
        .zip(right.chars())
        .take_while(|(a, b)| a == b)
        .count()
}

fn failure_reason(diagnostics: &[Diagnostic]) -> String {
    let errors: Vec<&str> = diagnostics
        .iter()
        .filter(|d| d.level == Level::Error)
        .map(|d| d.message.as_str())
        .collect();
    if !errors.is_empty() {
        return errors.join("; ");
    }
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    if messages.is_empty() {
        tr!("cannot load alias file", "无法加载别名文件").to_string()
    } else {
        messages.join("; ")
    }
}
