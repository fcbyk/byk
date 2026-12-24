//! 文件作用域执行：`--scope <目标>` 只在一个别名文件里找别名。
//!
//! 寻址分两类：裸名字（不含 `.` 和 `/`）是 tap 寻址，直接写名字就是执行
//! 那个 tap 的别名，不回退到相对路径；其余写法（`./hello`、`.`、`<dir>/`、
//! 绝对路径、`~/`）都是路径寻址。

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::file_path::{FilePathError, FilePathTarget, resolve_file_path};
use super::scan::load_alias_file_at;
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::model::taps;
use crate::model::{AliasFile, MergedConfig, ResolvedAlias};
use crate::resolve::{Diagnostic, Level, build_builtin_table, validate_filename};
use crate::utils::path::expand_home;

/// 建议最多给这么多条，再多就是噪声。
const MAX_SUGGESTIONS: usize = 5;

/// `--scope` 解析后的目标文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeTarget {
    pub path: PathBuf,
    /// 用户写的原值，用于错误提示与补全建议。
    pub label: String,
}

/// 解析 `--scope <目标>`：
///
/// - 裸名字（不含 `.` 和 `/`）→ tap 寻址，查注册表，不回退相对路径；
/// - 路径是目录（或带结尾分隔符）→ 该目录下的 `.byk.json`；
/// - 否则视为文件名，省略 `.byk.json` 时自动补上；
/// - 支持绝对路径、相对当前目录的路径与 `~/`。
pub fn resolve_scope_arg(layout: &PathLayout, arg: &str) -> Result<ScopeTarget, String> {
    if arg.is_empty() {
        return Err(invalid_scope_arg(arg));
    }
    if is_bare_name(arg) {
        return resolve_tap_arg(layout, arg);
    }
    resolve_scope_path(layout, arg)
}

/// 裸名字：不含路径分隔符与点号，也不以 `~` 开头——是 tap 名，不是路径。
fn is_bare_name(arg: &str) -> bool {
    !arg.starts_with('~') && !arg.contains(['.', '/', '\\'])
}

/// tap 寻址：只认注册表里的名字；找不到不回退，路径必须显式写 `./`。
fn resolve_tap_arg(layout: &PathLayout, name: &str) -> Result<ScopeTarget, String> {
    let registry = taps::load(&layout.config_path());
    if let Some(path) = registry.get(name) {
        return Ok(ScopeTarget {
            path: path.clone(),
            label: name.to_string(),
        });
    }
    Err(missing_tap(layout, name))
}

/// tap 不存在的报错；本地恰好有同名别名文件时加一条 `./` 引导。
fn missing_tap(layout: &PathLayout, name: &str) -> String {
    let mut message = trf!(
        "No tap named {}\nHint: register one with `byk -c tap {} <alias file>`; registered taps are listed by `byk -c tap`",
        "没有名为 {} 的 tap\n提示：用 `byk -c tap {} <别名文件>` 注册；已有 tap 用 `byk -c tap` 查看",
        name,
        name
    );

    let work_dir = layout.work_dir();
    if work_dir.join(format!("{name}.byk.json")).is_file() {
        message.push_str(&trf!(
            "\nNote: {}.byk.json exists in the current directory; relative paths must start with `./` (use `--scope ./{}`)",
            "\n提示：当前目录存在 {}.byk.json；相对路径需显式以 ./ 开头（写 `--scope ./{}`）",
            name,
            name
        ));
    } else if work_dir.join(name).join(".byk.json").is_file() {
        message.push_str(&trf!(
            "\nNote: {}/.byk.json exists in the current directory; relative paths must start with `./` (use `--scope ./{}/`)",
            "\n提示：当前目录存在 {}/.byk.json；相对路径需显式以 ./ 开头（写 `--scope ./{}/`）",
            name,
            name
        ));
    }
    message
}

/// 路径寻址：`--scope` 的值是一个明确的路径，不查 tap 注册表。
///
/// 供 `--scope` 的路径写法与 `-c tap` 注册目标共用。
pub(crate) fn resolve_scope_path(layout: &PathLayout, arg: &str) -> Result<ScopeTarget, String> {
    if arg.is_empty() {
        return Err(invalid_scope_arg(arg));
    }

    let expanded = expand_home(arg);
    let raw = if expanded.is_absolute() {
        expanded
    } else if expanded == Path::new(".") {
        layout.work_dir().to_path_buf()
    } else {
        layout.work_dir().join(expanded)
    };

    let is_dir = fs::metadata(&raw)
        .map(|meta| meta.is_dir())
        .unwrap_or(false)
        || arg.ends_with('/')
        || (cfg!(windows) && arg.ends_with('\\'));
    let path = if is_dir {
        raw.join(".byk.json")
    } else if raw
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".byk.json"))
    {
        raw
    } else {
        let mut name: OsString = raw.as_os_str().to_os_string();
        name.push(".byk.json");
        PathBuf::from(name)
    };

    let stem = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".byk.json"));
    if !stem.is_some_and(validate_filename) {
        return Err(invalid_scope_arg(arg));
    }

    Ok(ScopeTarget {
        path,
        label: arg.to_string(),
    })
}

/// 把一个写法解析为别名文件路径，供 `-c tap` 注册目标使用；不查 tap 注册表。
pub(crate) fn resolve_alias_file_path(layout: &PathLayout, arg: &str) -> Result<PathBuf, String> {
    resolve_scope_path(layout, arg).map(|target| target.path)
}

fn invalid_scope_arg(arg: &str) -> String {
    trf!(
        "Invalid scope: {}\nHint: use `<name>`, `.`, `<dir>/`, or an absolute path; names may contain only letters, digits, `-`, `_`, or CJK ideographs",
        "无效作用域：{}\n提示：写法为 `<名称>`、`.`、`<目录>/` 或绝对路径；名称只能包含字母、数字、`-`、`_` 或中日韩汉字",
        arg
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
        /// 用法行里的路径，形如 `--scope ops deploy`。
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

/// 按 `--scope <TAP | PATH>` 加载目标文件。
pub fn load_scope_file(layout: &PathLayout, arg: &str) -> Result<AliasFile, LoadFailure> {
    let target = resolve_scope_arg(layout, arg).map_err(LoadFailure::Failed)?;
    let path = target.path;

    let metadata = match fs::symlink_metadata(&path) {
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
        match fs::metadata(&path) {
            Ok(target) if target.is_file() => {}
            Ok(_) => {
                return Err(LoadFailure::Failed(trf!(
                    "symlink target is not a regular file: {}",
                    "符号链接目标不是普通文件：{}",
                    path.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let target = fs::read_link(&path)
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

    let vars = build_builtin_table(&layout.root_dir, layout.work_dir());
    let mut diagnostics = Vec::new();
    match load_alias_file_at(&path, &vars, &mut diagnostics) {
        Some(file) => Ok(file),
        None => Err(LoadFailure::Failed(failure_reason(&diagnostics))),
    }
}

/// 在单个文件里按空格段查找别名；空 `tokens` 落在文件根分组。
pub fn resolve_scoped(layout: &PathLayout, arg: &str, tokens: &[String]) -> ScopedLookup {
    let file = match load_scope_file(layout, arg) {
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
            path: usage_path(arg, &path),
            children,
        },
        Err(FilePathError::NotFound { path, siblings }) => ScopedLookup::NotFound {
            suggestions: suggestions(arg, &path, siblings),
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

/// 分组页的用法行：`--scope ops deploy`；空路径时只剩文件本身。
fn usage_path(arg: &str, segments: &[String]) -> String {
    if segments.is_empty() {
        format!("--scope {}", arg)
    } else {
        format!("--scope {} {}", arg, segments.join(" "))
    }
}

/// 同一层里能替换最后一段的 key，按共同前缀排序，一个字符都不共的丢掉。
fn suggestions(arg: &str, path: &[String], siblings: Vec<String>) -> Vec<String> {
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
            format!("--scope {} {}", arg, segments.join(" "))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().join(".byk"), temp.path().to_path_buf())
    }

    #[test]
    fn scope_arg_appends_suffix_when_missing() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let target = resolve_scope_arg(&layout, "./hello").unwrap();

        assert_eq!(target.path, temp.path().join("hello.byk.json"));
        assert_eq!(target.label, "./hello");
    }

    #[test]
    fn a_bare_name_addresses_a_tap_not_a_local_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        // 本地有 hello.byk.json 也不该被裸名字命中：裸名字只查 tap
        fs::write(temp.path().join("hello.byk.json"), "{}").unwrap();
        taps::set(
            &layout.config_path(),
            "hello",
            &temp.path().join("elsewhere").join("real.byk.json"),
        )
        .unwrap();

        let target = resolve_scope_arg(&layout, "hello").unwrap();

        assert_eq!(
            target.path,
            temp.path().join("elsewhere").join("real.byk.json")
        );
        assert_eq!(target.label, "hello");
    }

    #[test]
    fn a_missing_tap_never_falls_back_to_a_relative_path() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = resolve_scope_arg(&layout, "hello").unwrap_err();

        assert!(error.contains("No tap named hello"), "{error}");
        assert!(!error.contains("./hello"), "{error}");
    }

    #[test]
    fn a_missing_tap_points_at_a_local_file_with_a_dotslash_hint() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::write(temp.path().join("hello.byk.json"), "{}").unwrap();

        let error = resolve_scope_arg(&layout, "hello").unwrap_err();

        assert!(error.contains("No tap named hello"), "{error}");
        assert!(error.contains("./hello"), "{error}");
    }

    #[test]
    fn a_missing_tap_points_at_a_local_directory_file_with_a_dotslash_hint() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir_all(temp.path().join("ops")).unwrap();
        fs::write(temp.path().join("ops").join(".byk.json"), "{}").unwrap();

        let error = resolve_scope_arg(&layout, "ops").unwrap_err();

        assert!(error.contains("No tap named ops"), "{error}");
        assert!(error.contains("./ops/"), "{error}");
    }

    #[test]
    fn scope_arg_keeps_an_explicit_suffix() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let target = resolve_scope_arg(&layout, "hello.byk.json").unwrap();

        assert_eq!(target.path, temp.path().join("hello.byk.json"));
    }

    #[test]
    fn dot_points_at_the_anonymous_file_in_cwd() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let target = resolve_scope_arg(&layout, ".").unwrap();

        assert_eq!(target.path, temp.path().join(".byk.json"));
    }

    #[test]
    fn directory_argument_uses_its_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir(temp.path().join("www")).unwrap();

        // 裸名字现在是 tap 寻址：目录也要显式写 `./` 或带结尾分隔符
        let with_slash = resolve_scope_arg(&layout, "www/").unwrap();
        let dotted = resolve_scope_arg(&layout, "./www").unwrap();

        assert_eq!(with_slash.path, temp.path().join("www").join(".byk.json"));
        assert_eq!(dotted.path, temp.path().join("www").join(".byk.json"));
    }

    #[test]
    fn trailing_slash_forces_a_missing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let target = resolve_scope_arg(&layout, "missing/").unwrap();

        assert_eq!(target.path, temp.path().join("missing").join(".byk.json"));
    }

    #[test]
    fn absolute_path_is_used_as_is() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let abs = temp.path().join("ops.byk.json");

        let target = resolve_scope_arg(&layout, abs.to_str().unwrap()).unwrap();

        assert_eq!(target.path, abs);
    }

    #[test]
    fn invalid_scope_names_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = resolve_scope_arg(&layout, "bad.name").unwrap_err();
        assert!(error.contains("Invalid scope"), "{error}");
    }

    #[test]
    fn loads_and_looks_up_aliases_in_one_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::write(
            temp.path().join("hello.byk.json"),
            r#"{"dev": "echo dev", "group": {"sub": "echo sub"}}"#,
        )
        .unwrap();

        match resolve_scoped(&layout, "./hello", &["dev".into()]) {
            ScopedLookup::Found { resolved, .. } => {
                assert_eq!(resolved.source, "hello");
            }
            _ => panic!("expected a hit"),
        }
        match resolve_scoped(&layout, "./hello", &["missing".into()]) {
            ScopedLookup::NotFound {
                path, suggestions, ..
            } => {
                assert_eq!(path, "missing");
                assert!(
                    suggestions.is_empty() || suggestions[0].starts_with("--scope ./hello ")
                );
            }
            _ => panic!("expected a miss"),
        }
        assert!(matches!(
            resolve_scoped(&layout, "./nope", &[]),
            ScopedLookup::FileNotFound
        ));
    }

    #[test]
    fn directory_anonymous_file_is_addressable() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir(temp.path().join("www")).unwrap();
        fs::write(
            temp.path().join("www").join(".byk.json"),
            r#"{"x": "echo x"}"#,
        )
        .unwrap();

        match resolve_scoped(&layout, "www/", &["x".into()]) {
            ScopedLookup::Found { resolved, .. } => assert_eq!(resolved.source, "."),
            _ => panic!("expected a hit"),
        }
    }
}
