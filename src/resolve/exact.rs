//! 按文件 key 加载一个别名文件。
//!
//! 文件空间的寻址只需要「把 `work@ops` 变成一份解析好的文件」，具体下钻在
//! [`crate::resolve::lookup`] 里按段走。

use std::io;
use std::path::PathBuf;

use super::scan::load_alias_file;
use crate::model::PathLayout;
use crate::model::{AliasFile, Scope};
use crate::resolve::{Diagnostic, Level, build_builtin_table, validate_filename};

/// 加载失败的原因。
pub enum LoadFailure {
    NotFound,
    Failed(String),
}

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
    match load_alias_file(&dir, &scope, stem, &vars, &mut diagnostics) {
        Some(file) => Ok(file),
        None => Err(LoadFailure::Failed(failure_reason(&diagnostics))),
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
    layout.domains().parse(file_key)
}
