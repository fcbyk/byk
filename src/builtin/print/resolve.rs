//! `resolve`：别名解析后的完整信息，供人核对、供编辑器直接执行。
//!
//! `--json` 只能写在 `<key>` 之前：key 之后全是这个别名的参数，
//! `byk print resolve build --env --json` 里的 `--json` 是给别名的。

use std::path::PathBuf;

use colored::Colorize;
use serde::Serialize;

use crate::builtin;
use crate::execution;
use crate::model::{Mode, PathLayout};
use crate::resolve;

use super::{out, out_json};

/// 别名解析后的完整信息，供编辑器/插件直接执行。
#[derive(Serialize)]
struct ResolveResponse {
    key: String,
    source: String,
    #[serde(rename = "sourcePath")]
    source_path: Option<PathBuf>,
    command: String,
    cwd: PathBuf,
    paths: Vec<String>,
    /// `normal` / `interactive` / `silent`
    mode: &'static str,
    interactive: bool,
    description: Option<String>,
}

pub(super) fn run(args: &[String], json: bool, layout: &PathLayout) -> Result<i32, String> {
    // `--scope` 与命令行同一个写法：值之后全是这个文件里的路径与参数。
    let mut words = args;
    let mut scope: Option<String> = None;
    if words.first().map(String::as_str) == Some("--scope") {
        let Some(value) = words.get(1) else {
            return Err("missing <file> after --scope".to_string());
        };
        let Some(file_key) = resolve::parse_scope_value(layout, value) else {
            return Err(format!("invalid scope: {} (expected DOMAIN@NAME)", value));
        };
        scope = Some(file_key);
        words = &words[2..];
    }

    let key = match words.first() {
        Some(value) if !value.is_empty() => value,
        _ => return Err("missing <key>".to_string()),
    };

    // 内置命令不是别名：这个接口绝不能执行或创建文件
    if builtin::parse_name(key).is_some() {
        return Err(format!("not an alias (built-in command): {}", key));
    }

    let hit = match &scope {
        Some(file_key) => resolve::lookup_scoped(layout, file_key, words),
        None => resolve::lookup(layout, words),
    };
    let hit = match hit {
        Ok(hit) => hit,
        Err(failure) => return Err(failure.message()),
    };

    let rc: execution::ResolvedCommand = execution::prepare(&hit.resolved, &hit.remaining);

    let response = ResolveResponse {
        key: words.join(" "),
        source: hit.resolved.source.clone(),
        source_path: hit.resolved.source_path.clone(),
        command: rc.command,
        cwd: rc.cwd,
        paths: rc.paths,
        mode: rc.mode.as_str(),
        interactive: rc.mode == Mode::Interactive,
        description: rc.description,
    };

    if json {
        return out_json(&response);
    }
    out(&render(&response))
}

/// 文本形态：第一行就是那条命令，其余字段逐行标注。
///
/// 命令放第一行是为了 `byk print resolve dev | head -1` 直接拿到它——人读这个
/// 请求，多半是想看「到底会跑什么」。
fn render(response: &ResolveResponse) -> String {
    let mut text = format!("{}\n", response.command);
    text.push_str(&field("Cwd:", response.cwd.display()));
    if !response.paths.is_empty() {
        text.push_str(&field("Paths:", join_paths(&response.paths)));
    }
    text.push_str(&field("Mode:", response.mode));
    match &response.source_path {
        Some(path) => text.push_str(&field(
            "Source:",
            format!("{} ({})", response.source, path.display()),
        )),
        None => text.push_str(&field("Source:", &response.source)),
    }
    if let Some(description) = &response.description {
        text.push_str(&field("Desc:", description));
    }
    text
}

/// 标签补齐到同一列，值跟在后面；再长也至少留一个空格。
fn field(label: &str, value: impl std::fmt::Display) -> String {
    format!("{:<6} {}\n", label.yellow(), value)
}

/// PATH 是列表：按平台的列表分隔符拼回一行。
fn join_paths(paths: &[String]) -> String {
    match std::env::join_paths(paths) {
        Ok(joined) => joined.to_string_lossy().into_owned(),
        Err(_) => paths.join(if cfg!(windows) { ";" } else { ":" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response() -> ResolveResponse {
        ResolveResponse {
            key: "dev build".to_string(),
            source: "alias@ops".to_string(),
            source_path: Some(PathBuf::from("/tmp/ops.byk.json")),
            command: "docker run --rm app".to_string(),
            cwd: PathBuf::from("/tmp/app"),
            paths: Vec::new(),
            mode: "normal",
            interactive: false,
            description: Some("build the image".to_string()),
        }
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
    fn command_comes_first() {
        let text = strip_ansi(&render(&response()));
        assert_eq!(text.lines().next(), Some("docker run --rm app"));
    }

    #[test]
    fn every_field_is_labelled() {
        let text = strip_ansi(&render(&response()));
        assert!(text.contains("Cwd:   /tmp/app"), "{text}");
        assert!(text.contains("Mode:  normal"), "{text}");
        assert!(
            text.contains("Source: alias@ops (/tmp/ops.byk.json)"),
            "{text}"
        );
        assert!(text.contains("Desc:  build the image"), "{text}");
    }

    #[test]
    fn empty_fields_are_skipped() {
        let mut value = response();
        value.paths.clear();
        value.description = None;
        let text = strip_ansi(&render(&value));
        assert!(!text.contains("Paths:"), "{text}");
        assert!(!text.contains("Desc:"), "{text}");
    }

    #[test]
    fn resolve_needs_a_key() {
        let layout = PathLayout::with_name("fcbyk_test_print_resolve");
        let error = run(&[], false, &layout).unwrap_err();
        assert_eq!(error, "missing <key>");
    }
}
