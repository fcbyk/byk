//! 文件作用域执行：`<domain@file>` 文件地址只在一个别名文件里找别名。

use std::io;
use std::path::PathBuf;

use super::file_path::{FilePathError, FilePathTarget, resolve_file_path};
use super::scan::load_alias_file;
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::model::{AliasFile, MergedConfig, ResolvedAlias, Scope};
use crate::resolve::{Diagnostic, Level, build_builtin_table, validate_filename};

/// 建议最多给这么多条，再多就是噪声。
const MAX_SUGGESTIONS: usize = 5;

/// 文件地址 → `(域, 文件名)`；文件名按现有规则校验。
pub(crate) fn parse_scope(_layout: &PathLayout, value: &str) -> Option<(Scope, String)> {
    let (scope, stem) = crate::model::domain::parse(value)?;
    validate_filename(stem).then(|| (scope, stem.to_string()))
}

/// 文件地址解析失败时的报错：区分未知域、非法文件名与格式错误。
pub(crate) fn scope_error(_layout: &PathLayout, value: &str) -> String {
    if let Some(head) = crate::model::domain::unknown_prefix(value) {
        return trf!(
            "Unknown domain: {} (available: {})",
            "未知域：{}（可用：{}）",
            head,
            crate::model::domain::tokens()
        );
    }
    if let Some((_scope, stem)) = crate::model::domain::parse(value)
        && !validate_filename(stem)
    {
        return invalid_stem_message(stem);
    }
    trf!(
        "Invalid file address: {} (expected DOMAIN@NAME, e.g. work@hello)",
        "无效文件地址：{}（应为 DOMAIN@NAME，例如 work@hello）",
        value
    )
}

/// 新手写错文件名的报错：文件地址与方法共用同一句提示。
pub(crate) fn invalid_stem_message(stem: &str) -> String {
    trf!(
        "Invalid file name: {:?}\nHint: file name may contain only ASCII letters, digits, `-`, `_`, or CJK ideographs",
        "文件名无效：{:?}\n提示：文件名只能包含 ASCII 字母、数字、`-`、`_` 或中日韩表意文字",
        stem
    )
}

/// 文件作用域查找结果。
pub enum ScopedLookup {
    Found {
        resolved: ResolvedAlias,
        display_source: String,
        /// 命中的别名路径，点连接；不包含文件 key 与参数。
        key: String,
        remaining: Vec<String>,
    },
    /// 命中的是分组：不执行，交给终端列子别名。
    Group {
        /// 用法行里的路径，形如 `work@ops deploy`。
        path: String,
        children: MergedConfig,
    },
    FileNotFound,
    /// 文件存在，但读取、解析或链接目标加载失败。
    FileUnavailable {
        reason: String,
    },
    /// `path` 只有文件内的段，文件 key 由调用方补。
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

/// 按 `work@file` / `alias@file` 加载目标文件。
///
/// `work@` 指向当前目录，`alias@` 指向默认域目录。文件名不合法时视作不存在，避免路径穿越。
pub fn load_scope_file(layout: &PathLayout, file_key: &str) -> Result<AliasFile, LoadFailure> {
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
            return Err(LoadFailure::Failed(trf!(
                "cannot inspect {}: {}",
                "无法检查 {}：{}",
                path.display(),
                e
            )));
        }
    };

    if metadata.file_type().is_symlink() {
        match std::fs::metadata(&path) {
            Ok(target) if target.is_file() => {}
            Ok(_) => {
                return Err(LoadFailure::Failed(trf!(
                    "symlink target is not a regular file: {}",
                    "符号链接目标不是普通文件：{}",
                    path.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let target = std::fs::read_link(&path)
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

    let vars = build_builtin_table(&layout.root_dir, &cwd);
    let mut diagnostics = Vec::new();
    match load_alias_file(&dir, &scope, stem, &vars, &mut diagnostics) {
        Some(file) => Ok(file),
        None => Err(LoadFailure::Failed(failure_reason(&diagnostics))),
    }
}

/// 在单个文件里按空格段查找别名；空 `tokens` 落在文件根分组。
pub fn resolve_scoped(layout: &PathLayout, file_key: &str, tokens: &[String]) -> ScopedLookup {
    let file = match load_scope_file(layout, file_key) {
        Ok(file) => file,
        Err(LoadFailure::NotFound) => return ScopedLookup::FileNotFound,
        Err(LoadFailure::Failed(reason)) => return ScopedLookup::FileUnavailable { reason },
    };

    match resolve_file_path(&file, tokens) {
        Ok(FilePathTarget::Leaf {
            resolved,
            display_source,
            key,
            remaining,
        }) => ScopedLookup::Found {
            resolved,
            display_source,
            key,
            remaining,
        },
        Ok(FilePathTarget::Group { path, children }) => ScopedLookup::Group {
            path: usage_path(file_key, &path),
            children,
        },
        Err(FilePathError::NotFound { path, siblings }) => ScopedLookup::NotFound {
            suggestions: suggestions(file_key, &path, siblings),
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

/// 分组页的用法行：`work@ops deploy`；空路径时只剩文件本身。
fn usage_path(file_key: &str, segments: &[String]) -> String {
    if segments.is_empty() {
        file_key.to_string()
    } else {
        format!("{} {}", file_key, segments.join(" "))
    }
}

/// 同一层里能替换最后一段的 key，按共同前缀排序，一个字符都不共的丢掉。
fn suggestions(file_key: &str, path: &[String], siblings: Vec<String>) -> Vec<String> {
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
            format!("{} {}", file_key, segments.join(" "))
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

fn split_file_key<'a>(_layout: &PathLayout, file_key: &'a str) -> Option<(Scope, &'a str)> {
    crate::model::domain::parse(file_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn layout() -> PathLayout {
        PathLayout::from_dirs(PathBuf::from("/root"), PathBuf::from("/root/alias"))
    }

    #[test]
    fn scope_error_separates_unknown_domain_invalid_name_and_bad_address() {
        let layout = layout();
        assert!(scope_error(&layout, "nope@ops").starts_with("Unknown domain: nope"));
        assert!(scope_error(&layout, "work@a/b").starts_with("Invalid file name: \"a/b\""));
        assert!(scope_error(&layout, "@ops").starts_with("Invalid file address: @ops"));
    }
}
