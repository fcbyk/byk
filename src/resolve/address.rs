//! 文件地址解析：`<domain>@<file>` 只在入口层翻译成来源目录与文件名。
//!
//! 解析核心只按路径加载文件，不再认识域；域只负责把地址翻译成 `AliasSource`。

use std::io;
use std::path::PathBuf;

use super::file_path::{FilePathError, FilePathTarget, resolve_file_path};
use super::scan::load_alias_file;
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::model::{AliasFile, AliasSource, MergedConfig, ResolvedAlias, Scope, build_file_label};
use crate::resolve::{Diagnostic, Level, build_builtin_table, validate_filename};

/// 建议最多给这么多条，再多就是噪声。
const MAX_SUGGESTIONS: usize = 5;

/// 已翻译的文件地址：域已经变成来源（目录 + 标签 + 策略），核心只认这个结构。
#[derive(Clone, Debug)]
pub struct FileAddress {
    pub(crate) source: AliasSource,
    pub(crate) stem: String,
    /// 展示与诊断标签：`alias@ops`；不用于定位路径。
    pub(crate) label: String,
}

impl FileAddress {
    /// 把语法层解析出的域与文件名翻译成来源；域 → 目录的唯一翻译发生在这里。
    pub(crate) fn new(layout: &PathLayout, scope: &Scope, stem: &str) -> Option<Self> {
        let source = layout.source_of(scope)?;
        let label = build_file_label(stem, source.label);
        Some(Self {
            source,
            stem: stem.to_string(),
            label,
        })
    }

    /// 目标文件路径：`<来源目录>/<stem>.byk.json`，空 stem 为 `.byk.json`。
    pub(crate) fn path(&self) -> PathBuf {
        if self.stem.is_empty() {
            self.source.dir.join(".byk.json")
        } else {
            self.source.dir.join(format!("{}.byk.json", self.stem))
        }
    }
}

/// 文件地址写法 → `(域, 文件名)`；文件名按现有规则校验。
pub(crate) fn parse_scope(value: &str) -> Option<(Scope, String)> {
    let (scope, stem) = Scope::parse(value)?;
    validate_filename(stem).then(|| (scope, stem.to_string()))
}

/// 文件地址写法 → 已翻译地址（域 → 来源目录 + 文件名）。
pub(crate) fn parse_file_address(layout: &PathLayout, value: &str) -> Option<FileAddress> {
    let (scope, stem) = parse_scope(value)?;
    FileAddress::new(layout, &scope, &stem)
}

/// 文件作用域查找结果。
pub enum ScopedLookup {
    Found {
        resolved: ResolvedAlias,
        display_source: String,
        /// 命中的别名路径，点连接；不包含文件标签与参数。
        key: String,
        remaining: Vec<String>,
    },
    /// 命中的是分组：不执行，交给终端列子别名。
    Group {
        /// 用法行里的路径，形如 `alias.run work@ops deploy`。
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

/// 按已翻译地址加载目标文件；只按路径找文件，不再从标签反解域。
pub fn load_file(layout: &PathLayout, address: &FileAddress) -> Result<AliasFile, LoadFailure> {
    if !validate_filename(&address.stem) {
        return Err(LoadFailure::NotFound);
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let path = address.path();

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
    match load_alias_file(&address.source, &address.stem, &vars, &mut diagnostics) {
        Some(file) => Ok(file),
        None => Err(LoadFailure::Failed(failure_reason(&diagnostics))),
    }
}

/// 在单个文件里按空格段查找别名；空 `tokens` 落在文件根分组。
pub fn resolve_file(layout: &PathLayout, address: &FileAddress, tokens: &[String]) -> ScopedLookup {
    let file = match load_file(layout, address) {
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
            path: usage_path(&address.label, &path),
            children,
        },
        Err(FilePathError::NotFound { path, siblings }) => ScopedLookup::NotFound {
            suggestions: suggestions(&address.label, &path, siblings),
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

/// 分组页的用法行：`alias.run work@ops deploy`；空路径时只剩文件本身。
fn usage_path(file_label: &str, segments: &[String]) -> String {
    if segments.is_empty() {
        format!("alias.run {}", file_label)
    } else {
        format!("alias.run {} {}", file_label, segments.join(" "))
    }
}

/// 同一层里能替换最后一段的 key，按共同前缀排序，一个字符都不共的丢掉。
fn suggestions(file_label: &str, path: &[String], siblings: Vec<String>) -> Vec<String> {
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
            format!("{} {}", file_label, segments.join(" "))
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
