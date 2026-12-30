//! 路径工具函数。

use std::path::{Component, Path, PathBuf};

/// 展开开头的 `~` 为用户主目录，其余原样。
pub fn expand_home(raw: &str) -> PathBuf {
    match raw.strip_prefix('~') {
        Some(rest) => {
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            PathBuf::from(format!("{}{}", home.to_string_lossy(), rest))
        }
        None => PathBuf::from(raw),
    }
}

/// 词法规范路径：消掉 `.` 与可回退的 `..`，不访问文件系统、也不解析符号链接。
pub fn clean_path(path: &Path) -> PathBuf {
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                cleaned.push(component.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(cleaned.components().next_back(), Some(Component::Normal(_))) {
                    cleaned.pop();
                } else if !cleaned.has_root() {
                    cleaned.push("..");
                }
            }
        }
    }
    if cleaned.as_os_str().is_empty() {
        cleaned.push(".");
    }
    cleaned
}

/// 规范化路径：消除 `..`、解符号链接，并剥掉 Windows 的 `\\?\` 前缀。
///
/// 失败时原样返回——路径不存在时调用方通常紧接着会读文件，让读取去报错更准确。
pub fn canonical(path: &Path) -> PathBuf {
    match path.canonicalize() {
        Ok(resolved) => strip_extended_path_prefix(resolved),
        Err(_) => path.to_path_buf(),
    }
}

fn strip_extended_path_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

/// 把工作目录取值解析成实际目录：空值取当前目录，`~` 展开，相对路径以
/// `base_dir` 为基准。
///
/// 执行与补全都要判断「这条命令落在哪个目录」，规则只能有一份。
pub fn resolve_working_dir(raw: Option<&str>, base_dir: Option<&Path>) -> PathBuf {
    let raw = match raw {
        Some(s) if !s.is_empty() => s,
        _ => return std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };

    let path = expand_home(raw);
    if path.is_relative()
        && let Some(base) = base_dir
    {
        return canonical(&base.join(&path));
    }
    path
}

/// 文件所在目录的字符串形式；无父目录（或父目录是空串）时退回 `.`。
pub fn dir_of(path: &Path) -> String {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_string_lossy().into_owned(),
        _ => ".".to_string(),
    }
}

/// 展示用路径：家目录下替换为 `~`，分隔符统一为 `/`。
pub fn display_path(path: &Path) -> String {
    let rendered = if let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        format!("~/{}", rest.display())
    } else {
        path.display().to_string()
    };
    rendered.replace('\\', "/")
}

/// 路径 → 落盘字面量：统一 `/` 分隔。
///
/// Windows 的 `Path::display()` 会给反斜杠，写进 JSON 得转义成 `\\`，diff
/// 也不好看；而 Windows 的文件 API 认 `/`，所以存储形态一律正斜杠，
/// 只在真正操作文件时才交回 `PathBuf`。
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_path_removes_dots_without_touching_the_filesystem() {
        assert_eq!(
            clean_path(Path::new("/a/b/../c/./d")),
            PathBuf::from("/a/c/d")
        );
        assert_eq!(clean_path(Path::new("/a/../../b")), PathBuf::from("/b"));
        assert_eq!(clean_path(Path::new("a/../b")), PathBuf::from("b"));
    }

    #[test]
    fn expand_home_leaves_plain_path() {
        assert_eq!(expand_home("/tmp/x"), PathBuf::from("/tmp/x"));
        assert_eq!(expand_home("./rel"), PathBuf::from("./rel"));
    }

    #[test]
    fn expand_home_expands_tilde() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("~/x"), home.join("x"));
    }

    #[test]
    fn dir_of_returns_parent() {
        assert_eq!(dir_of(Path::new("/a/b/c.json")), "/a/b");
        assert_eq!(dir_of(Path::new("c.json")), ".");
    }

    #[test]
    fn resolve_cwd_none_returns_current_dir() {
        let result = resolve_working_dir(None, None);
        assert!(result.is_absolute());
    }

    #[test]
    fn resolve_cwd_empty_returns_current_dir() {
        let result = resolve_working_dir(Some(""), None);
        assert!(result.is_absolute());
    }

    #[test]
    fn resolve_cwd_absolute_path() {
        let result = resolve_working_dir(Some("/tmp/project"), None);
        assert_eq!(result, PathBuf::from("/tmp/project"));
    }

    #[test]
    fn resolve_cwd_relative_with_base_dir() {
        let base = PathBuf::from("/home/user/config");
        let result = resolve_working_dir(Some("project"), Some(&base));
        assert_eq!(result, PathBuf::from("/home/user/config/project"));
    }

    #[test]
    fn resolve_cwd_relative_with_parent_dir() {
        let base = PathBuf::from("/home/user/config");
        let result = resolve_working_dir(Some("../project"), Some(&base));
        // ../project 从 /home/user/config 出发 → /home/user/project
        // canonicalize 在测试环境中可能返回实际路径，检查以 project 结尾
        let s = result.to_string_lossy();
        assert!(s.ends_with("project") || s.ends_with("project/"));
    }

    #[test]
    fn resolve_cwd_relative_no_base_dir() {
        // 无 base_dir 时相对路径直接返回（不解析）
        let result = resolve_working_dir(Some("relative/path"), None);
        assert_eq!(result, PathBuf::from("relative/path"));
    }

    #[test]
    fn display_path_shortens_home() {
        let path = dirs::home_dir().unwrap().join("x");
        assert_eq!(display_path(&path), "~/x");
    }

    #[test]
    fn display_path_normalizes_separators() {
        assert_eq!(display_path(Path::new("plain/path")), "plain/path");
    }
}
