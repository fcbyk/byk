//! `--scope <PATH>` 的路径补全。

use std::fs;
use std::path::{Path, PathBuf};

use crate::model::PathLayout;
use crate::resolve::validate_filename;

/// 补全 `--scope` 的路径参数：显式路径（`./`、`../`、绝对路径、`~/`）下的目录（带 `/`）
/// 与 `*.byk.json` 文件。
///
/// 裸名字是 tap 寻址，不是路径：这里不补当前目录，只有写成 `./` 才列出当前目录。
/// 目录用于继续下钻或回退到目录下的匿名 `.byk.json`；文件只列 `.byk.json`，
/// 并保留完整后缀，其他文件不是有效目标，不列入候选。
pub(crate) fn complete_file_args(partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial == "~" {
        return vec!["~/".to_string()];
    }
    if partial.starts_with('~') && !partial.starts_with("~/") && !partial.starts_with("~\\") {
        return Vec::new();
    }
    if partial == "." {
        return vec!["./".to_string()];
    }
    if partial == ".." {
        return vec!["../".to_string()];
    }
    if crate::resolve::is_bare_scope_arg(partial) {
        return Vec::new();
    }

    let prefix = match partial.rfind(['/', '\\']) {
        Some(index) => &partial[..=index],
        None => "",
    };
    let typed = &partial[prefix.len()..];

    let dir = if prefix.starts_with("~/") || prefix.starts_with("~\\") {
        home_dir(layout).join(&prefix[2..])
    } else if Path::new(prefix).is_absolute() {
        PathBuf::from(prefix)
    } else if prefix.is_empty() {
        layout.work_dir().to_path_buf()
    } else {
        layout.work_dir().join(prefix)
    };

    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let path = entry.path();
        if path.is_dir() {
            // 隐藏目录仍把 `.` 交给用户自己打；`.byk.json` 文件例外见下
            if name.starts_with('.') && !typed.starts_with('.') {
                continue;
            }
            candidates.push(format!("{prefix}{name}/"));
            continue;
        }
        let Some(stem) = name.strip_suffix(".byk.json") else {
            continue;
        };
        if validate_filename(stem) {
            // 保留后缀：显式 `.byk.json` 路径本身合法，也便于和目录区分；
            // 匿名 `.byk.json` 即使以 `.` 开头也必须出现
            candidates.push(format!("{prefix}{name}"));
        }
    }
    candidates.retain(|candidate| candidate.starts_with(partial));
    candidates.sort();
    candidates.dedup();
    candidates
}

/// 补全只收目录的参数（如 `check <目录>`）：目录带 `/` 便于继续下钻。
pub(crate) fn complete_dir_args(partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial == "~" {
        return vec!["~/".to_string()];
    }
    if partial.starts_with('~') && !partial.starts_with("~/") && !partial.starts_with("~\\") {
        return Vec::new();
    }

    let prefix = match partial.rfind(['/', '\\']) {
        Some(index) => &partial[..=index],
        None => "",
    };
    let typed = &partial[prefix.len()..];

    let dir = if prefix.starts_with("~/") || prefix.starts_with("~\\") {
        home_dir(layout).join(&prefix[2..])
    } else if Path::new(prefix).is_absolute() {
        PathBuf::from(prefix)
    } else {
        layout.work_dir().join(prefix)
    };

    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    if partial.is_empty() {
        candidates.push(".".to_string());
    }
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') && !typed.starts_with('.') {
            continue;
        }
        if entry.path().is_dir() {
            candidates.push(format!("{prefix}{name}/"));
        }
    }
    candidates.retain(|candidate| candidate.starts_with(partial));
    candidates.sort();
    candidates
}

/// 家目录：`root_dir` 默认是 `~/.byk`，取其父目录；测试里 `from_dirs` 指向临时目录时也成立。
fn home_dir(layout: &PathLayout) -> PathBuf {
    layout
        .root_dir
        .parent()
        .map(Path::to_path_buf)
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default())
}
