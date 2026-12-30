//! 本地别名文件路径解析：`file` 的 clone/merge/link 来源与 `alias.resolve` 共用。
//!
//! 目标写成普通路径即可：允许省略 `.byk.json`；目录表示取该目录下的匿名文件
//! （`.byk.json`）。规则与 `file` 的本地来源完全一致，只在这个模块维护一份。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::i18n::{tr, trf};
use crate::utils::path::expand_home;

use super::format::validate_filename;

/// 本地别名文件路径定位失败的原因。
#[derive(Debug)]
pub(crate) enum FileRefError {
    Empty,
    CurrentDir(io::Error),
    NotFound { tried: Vec<PathBuf> },
    NotFile(PathBuf),
    Inspect { path: PathBuf, error: io::Error },
}

impl FileRefError {
    /// `file` 本地来源沿用的文案。
    pub(crate) fn source_message(&self) -> String {
        match self {
            Self::Empty => tr!("Source is empty", "来源为空").to_string(),
            Self::CurrentDir(error) => trf!(
                "Failed to resolve current directory: {}",
                "解析当前目录失败：{}",
                error
            ),
            Self::NotFound { tried } => not_found_message(
                tried,
                trf!("Source not found: {}", "找不到来源：{}", tried[0].display()),
                tr!("Also tried:", "还尝试了："),
            ),
            Self::NotFile(path) => trf!(
                "Source is not a file: {}",
                "来源不是文件：{}",
                path.display()
            ),
            Self::Inspect { path, error } => trf!(
                "Failed to inspect {}: {}",
                "检查 {} 失败：{}",
                path.display(),
                error
            ),
        }
    }

    /// `alias.resolve` 的路径错误文案。
    pub(crate) fn alias_message(&self) -> String {
        match self {
            Self::Empty => {
                tr!("alias file path must not be empty", "别名文件路径不能为空").to_string()
            }
            Self::CurrentDir(error) => trf!(
                "cannot read current directory: {}",
                "无法读取当前目录：{}",
                error
            ),
            Self::NotFound { tried } => not_found_message(
                tried,
                trf!(
                    "alias file not found: {}",
                    "找不到别名文件：{}",
                    tried[0].display()
                ),
                tr!("Also tried:", "还尝试了："),
            ),
            Self::NotFile(path) => trf!("not a file: {}", "不是文件：{}", path.display()),
            Self::Inspect { path, error } => trf!(
                "cannot inspect {}: {}",
                "无法检查 {}：{}",
                path.display(),
                error
            ),
        }
    }
}

fn not_found_message(tried: &[PathBuf], mut message: String, also_label: &str) -> String {
    if tried.len() > 1 {
        let rest: Vec<String> = tried[1..]
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        message.push_str(&trf!("\n{} {}", "\n{} {}", also_label, rest.join(", ")));
    }
    message
}

/// 按 clone 本地目标的规则把用户输入的路径定位成实际别名文件。
///
/// `~` 展开，相对路径按当前目录；目录落到目录下的 `.byk.json`；合法裸名字
/// 字面优先，缺失再补 `.byk.json`。
pub(crate) fn locate_alias_file(spec: &str) -> Result<PathBuf, FileRefError> {
    if spec.is_empty() {
        return Err(FileRefError::Empty);
    }
    let expanded = expand_home(spec);
    let raw = if expanded.is_relative() {
        current_dir()?.join(expanded)
    } else {
        expanded
    };
    select_raw_source(spec, raw)
}

fn current_dir() -> Result<PathBuf, FileRefError> {
    std::env::current_dir().map_err(FileRefError::CurrentDir)
}

/// 裸路径的解析规则：字面优先，找不到再补 `.byk.json`，目录则读匿名文件。
///
/// 目录形态（`.`、`..`、结尾 `/`）直接指向目录里的 `.byk.json`；只有能构成合法
/// 别名文件名的裸名字才补后缀（`hello.txt`、带空格的路径保持字面）。裸名字先读
/// 字面文件，字面缺失才回退 `tool.byk.json`。
/// 解析 `alias.file` 的目标路径：按别名文件命名规则直接构造，不探测文件是否存在。
///
/// `~` 展开、相对路径按当前目录；目录形态（`.`、`..`、结尾 `/`）取目录下的 `.byk.json`；
/// 合法裸名字补 `.byk.json`；已有 `.byk.json` 后缀的保持原样。目标不存在、是目录或
/// 是链接都交给后续动词按自己的语义报错。
pub(crate) fn locate_target_file(spec: &str) -> Result<PathBuf, FileRefError> {
    construct_target_path(spec)
}

fn construct_target_path(spec: &str) -> Result<PathBuf, FileRefError> {
    if spec.is_empty() {
        return Err(FileRefError::Empty);
    }
    let expanded = expand_home(spec);
    let raw = if expanded.is_relative() {
        current_dir()?.join(expanded)
    } else {
        expanded
    };
    if is_dot_path(spec) || ends_with_separator(spec) {
        return Ok(raw.join(".byk.json"));
    }
    let last = raw.file_name().and_then(|name| name.to_str()).unwrap_or("");
    if last.ends_with(".byk.json") {
        return Ok(raw);
    }
    if validate_filename(last) {
        return Ok(append_suffix(&raw, ".byk.json"));
    }
    Ok(raw)
}

pub(crate) fn select_raw_source(spec: &str, raw: PathBuf) -> Result<PathBuf, FileRefError> {
    let last = Path::new(spec)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");

    if is_dot_path(spec) || ends_with_separator(spec) {
        let anonymous = raw.join(".byk.json");
        require_file(&anonymous)?;
        return Ok(anonymous);
    }

    if !validate_filename(last) {
        require_file(&raw)?;
        return Ok(raw);
    }

    let mut tried = Vec::with_capacity(3);

    let raw_is_dir = match probe(&raw)? {
        Some(meta) if meta.is_file() => return Ok(raw),
        Some(meta) if meta.is_dir() => true,
        Some(_) => return Err(FileRefError::NotFile(raw)),
        None => false,
    };
    tried.push(raw.clone());

    let suffixed = append_suffix(&raw, ".byk.json");
    match probe(&suffixed)? {
        Some(meta) if meta.is_file() => return Ok(suffixed),
        _ => tried.push(suffixed),
    }

    if raw_is_dir {
        let anonymous = raw.join(".byk.json");
        match probe(&anonymous)? {
            Some(meta) if meta.is_file() => return Ok(anonymous),
            _ => tried.push(anonymous),
        }
    }

    Err(FileRefError::NotFound { tried })
}

fn require_file(path: &Path) -> Result<(), FileRefError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(FileRefError::NotFile(path.to_path_buf())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(FileRefError::NotFound {
            tried: vec![path.to_path_buf()],
        }),
        Err(error) => Err(FileRefError::Inspect {
            path: path.to_path_buf(),
            error,
        }),
    }
}

fn probe(path: &Path) -> Result<Option<fs::Metadata>, FileRefError> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(FileRefError::Inspect {
            path: path.to_path_buf(),
            error,
        }),
    }
}

pub(crate) fn is_dot_path(spec: &str) -> bool {
    let trimmed = spec.trim_end_matches(|c: char| c == '/' || (cfg!(windows) && c == '\\'));
    trimmed == "." || trimmed == ".."
}

pub(crate) fn ends_with_separator(spec: &str) -> bool {
    spec.ends_with('/') || (cfg!(windows) && spec.ends_with('\\'))
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut text = path.as_os_str().to_os_string();
    text.push(suffix);
    PathBuf::from(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_targets_use_the_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("proj");
        fs::create_dir_all(&dir).unwrap();
        let anonymous = dir.join(".byk.json");
        fs::write(&anonymous, "{}").unwrap();

        assert_eq!(locate_alias_file(dir.to_str().unwrap()).unwrap(), anonymous);
        assert_eq!(
            locate_alias_file(format!("{}/", dir.display()).as_str()).unwrap(),
            anonymous
        );
    }

    #[test]
    fn bare_name_prefers_literal_then_suffix() {
        let temp = tempfile::tempdir().unwrap();
        let name = temp.path().join("ops");
        fs::write(&name, "{}").unwrap();
        assert_eq!(locate_alias_file(name.to_str().unwrap()).unwrap(), name);

        let suffixed = temp.path().join("release.byk.json");
        fs::write(&suffixed, "{}").unwrap();
        assert_eq!(
            locate_alias_file(temp.path().join("release").to_str().unwrap()).unwrap(),
            suffixed
        );
    }

    #[test]
    fn missing_path_lists_candidates() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("ops");
        let error = locate_alias_file(missing.to_str().unwrap()).unwrap_err();
        let message = error.alias_message();
        assert!(message.starts_with("alias file not found:"), "{message}");
        assert!(message.contains("ops"), "{message}");
        assert!(message.contains("ops.byk.json"), "{message}");
        assert!(message.contains("Also tried:"), "{message}");
        assert!(error.source_message().starts_with("Source not found:"));
    }

    #[test]
    fn empty_and_directory_named_byk_json_are_reported() {
        assert_eq!(
            locate_alias_file("").unwrap_err().alias_message(),
            "alias file path must not be empty"
        );

        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("dir.byk.json");
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            locate_alias_file(dir.to_str().unwrap())
                .unwrap_err()
                .alias_message(),
            format!("not a file: {}", dir.display())
        );
    }
}
