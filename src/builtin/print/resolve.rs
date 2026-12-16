//! `resolve`：别名解析后的完整信息，供人核对、供编辑器直接执行。
//!
//! `--json` 只能写在 `<key>` 之前：key 之后全是这个别名的参数，
//! `byk -c print resolve build --env --json` 里的 `--json` 是给别名的。

use std::path::PathBuf;

use colored::Colorize;
use serde::Serialize;

use crate::execution;
use crate::model::{Mode, PathLayout};
use crate::resolve;

use super::{out, out_json};
use crate::i18n::{tr, trf};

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
    let (scope, words) = split_target(layout, args)?;

    if words.first().is_none_or(|value| value.is_empty()) {
        return Err(tr!("missing <key>", "缺少 <键>").to_string());
    }

    let hit = match &scope {
        Some(file_key) => resolve::lookup_scoped(layout, file_key, &words),
        None => resolve::lookup(layout, &words),
    };
    let hit = match hit {
        Ok(hit) => hit,
        Err(failure) => return Err(failure.message()),
    };

    let rc: execution::ResolvedCommand = execution::prepare(&hit.resolved, &hit.remaining);

    let response = ResolveResponse {
        key: hit.key.clone(),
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

/// 解析 `--scope` 与旧式点号写法，返回文件 key 与空格分隔的查找词。
///
/// `work@ops.dev.build` 是旧写法：第一个点把文件 key 与别名路径分开。
/// 别名 key 本身不允许点，所以拆开没有歧义。
fn split_target(
    layout: &PathLayout,
    args: &[String],
) -> Result<(Option<String>, Vec<String>), String> {
    let mut scope: Option<String> = None;
    let mut words: Vec<String> = args.to_vec();

    if words.first().map(String::as_str) == Some("--scope") {
        let Some(value) = words.get(1) else {
            return Err(tr!("missing <file> after --scope", "--scope 后缺少 <file>").to_string());
        };
        let Some(file_key) = resolve::parse_scope_value(layout, value) else {
            return Err(trf!(
                "invalid scope: {} (expected DOMAIN@NAME)",
                "无效作用域：{}（应为 DOMAIN@NAME）",
                value
            ));
        };
        scope = Some(file_key);
        words = words[2..].to_vec();
    }

    let Some((head, tail)) = words.first().and_then(|first| first.split_once('.')) else {
        return Ok((scope, words));
    };
    let mut tokens: Vec<String> = Vec::new();
    if scope.is_none() && head.contains('@') {
        let Some(file_key) = resolve::parse_scope_value(layout, head) else {
            return Err(trf!(
                "invalid scope: {} (expected DOMAIN@NAME)",
                "无效作用域：{}（应为 DOMAIN@NAME）",
                head
            ));
        };
        scope = Some(file_key);
    } else {
        tokens.push(head.to_string());
    }
    tokens.extend(tail.split('.').map(str::to_string));
    tokens.extend_from_slice(&words[1..]);
    Ok((scope, tokens))
}

/// 文本形态：第一行就是那条命令，其余字段逐行标注。
///
/// 命令放第一行是为了 `byk -c print resolve dev | head -1` 直接拿到它——人读这个
/// 请求，多半是想看「到底会跑什么」。
fn render(response: &ResolveResponse) -> String {
    let mut text = format!("{}\n", response.command);
    text.push_str(&field(tr!("Cwd:", "工作目录:"), response.cwd.display()));
    if !response.paths.is_empty() {
        text.push_str(&field(tr!("Paths:", "路径:"), join_paths(&response.paths)));
    }
    text.push_str(&field(tr!("Mode:", "模式:"), response.mode));
    match &response.source_path {
        Some(path) => text.push_str(&field(
            tr!("Source:", "来源:"),
            format!("{} ({})", response.source, path.display()),
        )),
        None => text.push_str(&field(tr!("Source:", "来源:"), &response.source)),
    }
    if let Some(description) = &response.description {
        text.push_str(&field(tr!("Desc:", "描述:"), description));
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
            key: "dev.build".to_string(),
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

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn legacy_dotted_form_carries_the_scope() {
        let layout = PathLayout::with_name("fcbyk_test_print_resolve_legacy");
        let (scope, words) =
            split_target(&layout, &args(&["work@ops.dev.build", "--env", "prod"])).unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build", "--env", "prod"]));
    }

    #[test]
    fn legacy_dotted_form_works_after_scope() {
        let layout = PathLayout::with_name("fcbyk_test_print_resolve_legacy2");
        let (scope, words) =
            split_target(&layout, &args(&["--scope", "work@ops", "dev.build"])).unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn bare_dotted_key_uses_the_merged_space() {
        let layout = PathLayout::with_name("fcbyk_test_print_resolve_legacy3");
        let (scope, words) = split_target(&layout, &args(&["dev.build"])).unwrap();
        assert_eq!(scope, None);
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn plain_words_are_untouched() {
        let layout = PathLayout::with_name("fcbyk_test_print_resolve_legacy4");
        let (scope, words) =
            split_target(&layout, &args(&["--scope", "work@ops", "dev", "build"])).unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn dotted_form_with_an_unknown_domain_is_an_error() {
        let layout = PathLayout::with_name("fcbyk_test_print_resolve_legacy5");
        let error = split_target(&layout, &args(&["nope@ops.dev"])).unwrap_err();
        assert!(error.contains("invalid scope"), "{error}");
    }
}
