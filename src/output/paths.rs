//! 打印 CLI 主目录下的位置与扫描到的别名文件路径，供 `cli.paths` / `cli.alias.paths` 使用。
//!
//! 只读：不创建任何东西，参数校验与帮助在对象层。

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use colored::Colorize;
use serde::Serialize;

use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::resolve;
use crate::utils::io::write_stdout;
use crate::utils::json;
use crate::utils::path::expand_home;

/// `paths` 的返回体：CLI 主目录下的三个位置，字段名与文本标签一一对应。
#[derive(Serialize)]
struct PathsResponse {
    root: PathBuf,
    alias: PathBuf,
    config: PathBuf,
}

/// 输出三个 CLI 位置（文本或 JSON）；对象模式 `cli.paths` 复用这一份实现。
pub(crate) fn report(json: bool, layout: &PathLayout) -> Result<(), String> {
    let response = response(layout);
    if json {
        return write_stdout(json::pretty_line(&response)?.as_bytes());
    }
    write_stdout(render(&response).as_bytes())
}

fn response(layout: &PathLayout) -> PathsResponse {
    PathsResponse {
        root: layout.root_dir.clone(),
        alias: layout.alias_dir(),
        config: layout.config_path(),
    }
}

/// 三个位置一行一个；前后各一空行，与其它内置命令的报告同形。
fn render(response: &PathsResponse) -> String {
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
    output.push('\n');
    output
}

/// 解析要扫描的路径：省略时用默认目录，`~` 展开，相对路径按调用目录解析为绝对路径。
pub(crate) fn alias_target(path: Option<&str>, default_dir: &Path) -> Result<PathBuf, String> {
    let raw = match path {
        Some("") => return Err(trf!("path must not be empty", "路径不能为空")),
        Some(raw) => raw,
        None => return Ok(default_dir.to_path_buf()),
    };
    let expanded = expand_home(raw);
    if expanded.is_absolute() {
        return Ok(expanded);
    }
    let cwd = std::env::current_dir().map_err(|e| {
        trf!(
            "cannot read current directory: {}",
            "无法读取当前目录：{}",
            e
        )
    })?;
    Ok(cwd.join(expanded))
}

/// 目标所在目录里的别名文件绝对路径，以及实际扫描的目录；目标是文件时取所在目录。
fn alias_file_listing(
    path: Option<&str>,
    default_dir: &Path,
) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let target = alias_target(path, default_dir)?;
    resolve::list_alias_paths(&target)
}

/// 文本输出：每行一个绝对路径，没有其它行；空目录输出空串。
fn render_alias_files(files: &[PathBuf]) -> String {
    let mut output = String::new();
    for path in files {
        output.push_str(&format!("{}\n", path.display()));
    }
    output
}

/// 输出指定目录中扫描到的别名文件路径（文本或 JSON）；对象模式 `cli.alias.paths` 使用。
///
/// 省略路径时扫描当前别名基础目录。
pub(crate) fn report_alias_files(
    json: bool,
    path: Option<&str>,
    layout: &PathLayout,
) -> Result<(), String> {
    let (dir, files) = alias_file_listing(path, &layout.alias_dir())?;
    if json {
        return write_stdout(json::pretty_line(&files)?.as_bytes());
    }
    // 空目录在交互终端里提示一句，避免「什么都没发生」的错觉；stdout 与退出码不受影响，
    // 非终端（管道/脚本）保持完全静默。
    if files.is_empty() && std::io::stderr().is_terminal() {
        eprintln!(
            "{}",
            trf!(
                "no alias files found in {}",
                "未找到别名文件：{}",
                dir.display()
            )
        );
    }
    write_stdout(render_alias_files(&files).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_builtin_paths")
    }

    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next();
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    #[test]
    fn response_matches_the_three_labels() {
        let layout = layout();
        let value = serde_json::to_value(response(&layout)).unwrap();
        assert_eq!(
            value,
            json!({
                "root": layout.root_dir,
                "alias": layout.alias_dir(),
                "config": layout.config_path(),
            })
        );
    }

    #[test]
    fn render_is_blank_padded_and_has_no_files() {
        let text = strip_ansi(&render(&response(&layout())));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[0], "");
        assert_eq!(lines[4], "");
        assert_eq!(lines[1].split(':').next(), Some("CLI Home"));
        assert_eq!(lines[2].split(':').next(), Some("Alias"));
        assert_eq!(lines[3].split(':').next(), Some("Config"));
    }

    #[test]
    fn render_alias_files_prints_one_path_per_line_without_padding() {
        let files = vec![
            PathBuf::from("/tmp/a/ops.byk.json"),
            PathBuf::from("/tmp/b/hello.byk.json"),
        ];
        assert_eq!(
            render_alias_files(&files),
            "/tmp/a/ops.byk.json\n/tmp/b/hello.byk.json\n"
        );
        assert_eq!(render_alias_files(&[]), "");
    }

    #[test]
    fn alias_file_listing_returns_sorted_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.byk.json"), "not json").unwrap();
        std::fs::write(dir.path().join("a.byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "{}").unwrap();

        let root = crate::utils::path::canonical(dir.path());
        let (scanned, paths) = alias_file_listing(
            Some(dir.path().to_str().unwrap()),
            &dir.path().join("unused"),
        )
        .unwrap();
        assert_eq!(scanned, root);
        assert_eq!(
            paths,
            vec![root.join("a.byk.json"), root.join("b.byk.json")]
        );
    }

    #[test]
    fn alias_file_listing_json_is_a_plain_path_array() {
        let files = vec![PathBuf::from("/tmp/a.byk.json")];
        assert_eq!(
            json::pretty_line(&files).unwrap(),
            "[\n  \"/tmp/a.byk.json\"\n]\n"
        );
    }

    #[test]
    fn alias_file_listing_uses_parent_of_file_and_rejects_missing_and_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ops.byk.json");
        std::fs::write(&file, "{}").unwrap();

        let root = crate::utils::path::canonical(dir.path());
        let (scanned, paths) =
            alias_file_listing(Some(file.to_str().unwrap()), &dir.path().join("unused")).unwrap();
        assert_eq!(scanned, root);
        assert_eq!(paths, vec![root.join("ops.byk.json")]);

        let missing = dir.path().join("missing");
        assert_eq!(
            alias_file_listing(Some(missing.to_str().unwrap()), &dir.path().join("unused"))
                .unwrap_err(),
            format!("path not found: {}", missing.display())
        );
        assert_eq!(
            alias_file_listing(Some(""), &dir.path().join("unused")).unwrap_err(),
            "path must not be empty"
        );
    }

    #[test]
    fn alias_file_listing_defaults_to_the_given_directory() {
        let dir = tempfile::tempdir().unwrap();
        let default = dir.path().join("base");
        std::fs::create_dir_all(&default).unwrap();
        std::fs::write(default.join("ops.byk.json"), "{}").unwrap();

        let root = crate::utils::path::canonical(&default);
        let (scanned, paths) = alias_file_listing(None, &default).unwrap();
        assert_eq!(scanned, root);
        assert_eq!(paths, vec![root.join("ops.byk.json")]);
    }
}
