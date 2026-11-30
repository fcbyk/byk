//! 文件作用域精确语法：解析、加载与精确 key 查找。

use std::io;
use std::path::PathBuf;

use super::file_path::{FilePathTarget, resolve_file_path};
use super::scan::load_alias_file;
use crate::model::PathLayout;
use crate::model::{AliasFile, MergedConfig, ResolvedAlias, Scope, build_file_key};
use crate::resolve::{Diagnostic, Level, build_builtin_table, validate_filename};

/// 解析 `work@file.key` / `alias@file.key`，返回 `(file_key, alias_key)`。
///
/// `work@.build` 的 file_key 是 `work@`（匿名文件）；没有点号或 key 为空时返回 `None`。
/// `special@` 没有别名键，不参与点号语法。
pub fn parse_exact_syntax(layout: &PathLayout, input: &str) -> Option<(String, String)> {
    let (scope, rest) = layout.domains().parse(input)?;
    if scope == Scope::Special {
        return None;
    }

    let dot_idx = rest.find('.')?;
    let file_name = &rest[..dot_idx];
    let alias_key = &rest[dot_idx + 1..];
    if alias_key.is_empty() {
        return None;
    }

    Some((build_file_key(file_name, &scope), alias_key.to_string()))
}

/// 精确执行结果。
pub enum ExactLookup {
    Found {
        resolved: ResolvedAlias,
        display_source: String,
    },
    /// 命中的是分组：不执行，交给终端列子别名。
    Group {
        path: String,
        children: MergedConfig,
    },
    FileNotFound,
    /// 文件存在，但读取、解析或链接目标加载失败。
    FileUnavailable {
        reason: String,
    },
    KeyNotFound,
    /// `$` 开头的路径段是保留字段或给其他程序的自定义字段，永远不是别名。
    ReservedField {
        key: String,
    },
}

/// 目标文件加载失败的原因。
pub enum LoadFailure {
    NotFound,
    Failed(String),
}

/// 按 `work@file` / `alias@file` 加载目标文件。
///
/// `work@` 指向当前目录，`alias@` 指向默认域目录。文件名不合法时视作不存在，避免路径穿越。
pub fn load_file_by_key(layout: &PathLayout, file_key: &str) -> Result<AliasFile, LoadFailure> {
    let Some((scope, stem)) = split_file_key(layout, file_key) else {
        return Err(LoadFailure::NotFound);
    };
    if !validate_filename(stem) {
        return Err(LoadFailure::NotFound);
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(dir) = layout.root_of(&scope) else {
        return Err(LoadFailure::NotFound);
    };
    let path = dir.join(format!("{}.byk.json", stem));

    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadFailure::NotFound),
        Err(e) => {
            return Err(LoadFailure::Failed(format!(
                "cannot inspect {}: {}",
                path.display(),
                e
            )));
        }
    };

    if metadata.file_type().is_symlink() {
        match std::fs::metadata(&path) {
            Ok(target) if target.is_file() => {}
            Ok(_) => {
                return Err(LoadFailure::Failed(format!(
                    "symlink target is not a regular file: {}",
                    path.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let target = std::fs::read_link(&path)
                    .map(|target| target.display().to_string())
                    .unwrap_or_else(|_| "unknown".to_string());
                return Err(LoadFailure::Failed(format!(
                    "broken symlink: target does not exist: {}",
                    target
                )));
            }
            Err(e) => {
                return Err(LoadFailure::Failed(format!(
                    "cannot read symlink target: {}",
                    e
                )));
            }
        }
    } else if !metadata.is_file() {
        return Err(LoadFailure::Failed(format!(
            "not a regular file: {}",
            path.display()
        )));
    }

    let vars = build_builtin_table(&layout.root_dir, &cwd);
    let mut diagnostics = Vec::new();
    match load_alias_file(layout, &dir, &scope, stem, &vars, &mut diagnostics) {
        Some(file) => Ok(file),
        None => Err(LoadFailure::Failed(failure_reason(&diagnostics))),
    }
}

/// 解析目标文件来响应 `work@file.key` / `alias@file.key`。
pub fn resolve_exact_alias(layout: &PathLayout, file_key: &str, alias_key: &str) -> ExactLookup {
    let file = match load_file_by_key(layout, file_key) {
        Ok(file) => file,
        Err(LoadFailure::NotFound) => return ExactLookup::FileNotFound,
        Err(LoadFailure::Failed(reason)) => return ExactLookup::FileUnavailable { reason },
    };

    if alias_key.split('.').any(|part| part.starts_with('$')) {
        return ExactLookup::ReservedField {
            key: alias_key.to_string(),
        };
    }

    let segments: Vec<String> = alias_key.split('.').map(str::to_string).collect();
    match resolve_file_path(&file, &segments) {
        // 精确 key 必须消费所有段并恰好落到叶子；提前停在叶子不算命中。
        Ok(FilePathTarget::Leaf {
            resolved,
            display_source,
            remaining,
        }) if remaining.is_empty() => ExactLookup::Found {
            resolved,
            display_source,
        },
        Ok(FilePathTarget::Group { path, children }) => ExactLookup::Group { path, children },
        _ => ExactLookup::KeyNotFound,
    }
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
        "cannot load alias file".to_string()
    } else {
        messages.join("; ")
    }
}

fn split_file_key<'a>(layout: &PathLayout, file_key: &'a str) -> Option<(Scope, &'a str)> {
    let (scope, stem) = layout.domains().parse(file_key)?;
    if scope == Scope::Special {
        return None;
    }
    Some((scope, stem))
}
