//! `byk -c resolve`：别名解析后的完整信息，供人核对、供编辑器直接执行。
//!
//! 只读：从不运行别名、从不写磁盘。`--json` 只能写在 `<key>` 之前：key 之后
//! 全是这个别名的参数，`byk -c resolve build --env --json` 里的 `--json`
//! 是给别名的。

use std::path::PathBuf;

use colored::Colorize;
use serde::Serialize;

use crate::execution;
use crate::i18n::{Text, tr, trf};
use crate::model::{Mode, PathLayout};
use crate::output::table;
use crate::resolve;
use crate::utils::io::write_stdout;
use crate::utils::json;

const USAGE: Text = Text::new(
    "byk -c resolve [OPTIONS] <key> [args...]",
    "byk -c resolve [选项] <键> [参数...]",
);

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

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--scope" => Some(tr!(
            "Resolve inside one alias file; everything after <key> goes to the alias",
            "只在一个别名文件里解析；<键> 之后的参数都传给别名"
        )),
        "--json" => Some(tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        )),
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// `<key>` 之前补本命令的开关；key 之后全是别名的参数，不归 byk 补。
pub(crate) fn complete(args: &[String], partial: &str) -> Vec<String> {
    if !partial.starts_with('-') || key_present(args) {
        return Vec::new();
    }
    ["--scope", "--json", "--help", "-h"]
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 已经出现过 `<key>` 了吗：`--scope` 连同它的值一起跳过。
fn key_present(args: &[String]) -> bool {
    let mut index = 0;
    while let Some(word) = args.get(index) {
        if word == "--scope" {
            index += 2;
            continue;
        }
        if word.starts_with('-') {
            index += 1;
            continue;
        }
        return true;
    }
    false
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    // 裸执行是帮助页；只给开关没给 key 仍然是缺参数
    if args.is_empty() {
        return write_stdout(help().as_bytes());
    }

    let (json, args) = strip_json_until_key(args);
    let Some((first, rest)) = args.split_first() else {
        return Err(tr!("missing <key>", "缺少 <键>").to_string());
    };
    if matches!(first.as_str(), "-h" | "--help") {
        if let Some(extra) = rest.first() {
            return Err(trf!(
                "help takes no arguments, got {:?}",
                "help 不接受参数，多出 {:?}",
                extra
            ));
        }
        return write_stdout(help().as_bytes());
    }

    let (scope, words) = split_target(layout, &args)?;
    if let Some(flag) = words.first().filter(|word| word.starts_with('-')) {
        return Err(trf!(
            "Unknown option: {}\nHint: run `byk -c resolve -h`",
            "未知选项：{}\n提示：运行 `byk -c resolve -h`",
            flag
        ));
    }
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
        return write_stdout(json::pretty_line(&response)?.as_bytes());
    }
    write_stdout(render(&response).as_bytes())
}

/// 剥掉 `<key>` 之前的 `--json` 并报出有没有要求过它。
///
/// `--scope <file>` 成对跳过，第一个非开关是 key，之后不再剥。
fn strip_json_until_key(args: &[String]) -> (bool, Vec<String>) {
    let mut json = false;
    let mut rest = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--json" {
            json = true;
            index += 1;
            continue;
        }
        if arg == "--scope" {
            rest.push(arg.clone());
            if let Some(value) = args.get(index + 1) {
                rest.push(value.clone());
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        if arg.starts_with('-') {
            rest.push(arg.clone());
            index += 1;
            continue;
        }
        // 第一个非开关词是 key（对未知的 `--scope` 取值也一样）：
        // 从这里往后全是别名的参数，原样交出去
        rest.extend_from_slice(&args[index..]);
        break;
    }
    (json, rest)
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
/// 命令放第一行是为了 `byk -c resolve dev | head -1` 直接拿到它——人读这个
/// 命令，多半是想看「到底会跑什么」。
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

fn options() -> Vec<(String, &'static str)> {
    vec![
        (
            "--scope <file>".to_string(),
            describe("--scope").unwrap_or_default(),
        ),
        ("--json".to_string(), describe("--json").unwrap_or_default()),
        (
            "--help, -h".to_string(),
            tr!("Show this help", "显示此帮助"),
        ),
    ]
}

fn help() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Resolve an alias without running it: final command, working directory, PATH prefixes, and execution mode.\n\nNothing is executed and nothing is written.\n\n",
        "解析一个别名但不执行：返回最终命令、工作目录、PATH 前缀与执行方式。\n\n不执行任何东西，也不写磁盘。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").bold().green(),
        USAGE.get()
    ));
    output.push_str(&format!(
        "  {}  {}\n\n",
        tr!("<key>", "<键>").cyan().bold(),
        tr!(
            "Alias path in the merged space, descended by spaces",
            "合并空间里的别名路径，按空格逐词下钻"
        )
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &options()));
    output.push('\n');
    output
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

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_builtin_resolve")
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
        let error = run(&args(&["--json"]), &layout()).unwrap_err();
        assert_eq!(error, "missing <key>");
    }

    #[test]
    fn bare_call_is_the_help_page() {
        let layout = layout();
        assert!(run(&[], &layout).is_ok());
        assert!(run(&args(&["-h"]), &layout).is_ok());
    }

    #[test]
    fn help_takes_no_arguments() {
        let error = run(&args(&["-h", "extra"]), &layout()).unwrap_err();
        assert!(error.contains("help takes no arguments"), "{error}");
    }

    #[test]
    fn unknown_options_before_the_key_are_refused() {
        let error = run(&args(&["--bogus", "dev"]), &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
    }

    #[test]
    fn json_after_the_key_belongs_to_the_alias() {
        let (json, rest) = strip_json_until_key(&args(&["dev", "build", "--json"]));
        assert!(!json);
        assert_eq!(rest, ["dev", "build", "--json"]);
    }

    #[test]
    fn scope_value_is_not_stripped() {
        let (json, rest) = strip_json_until_key(&args(&["--scope", "work@ops", "--json", "dev"]));
        assert!(json);
        assert_eq!(rest, ["--scope", "work@ops", "dev"]);
    }

    #[test]
    fn legacy_dotted_form_carries_the_scope() {
        let layout = layout();
        let (scope, words) =
            split_target(&layout, &args(&["work@ops.dev.build", "--env", "prod"])).unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build", "--env", "prod"]));
    }

    #[test]
    fn legacy_dotted_form_works_after_scope() {
        let layout = layout();
        let (scope, words) =
            split_target(&layout, &args(&["--scope", "work@ops", "dev.build"])).unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn bare_dotted_key_uses_the_merged_space() {
        let (scope, words) = split_target(&layout(), &args(&["dev.build"])).unwrap();
        assert_eq!(scope, None);
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn plain_words_are_untouched() {
        let layout = layout();
        let (scope, words) =
            split_target(&layout, &args(&["--scope", "work@ops", "dev", "build"])).unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn dotted_form_with_an_unknown_domain_is_an_error() {
        let error = split_target(&layout(), &args(&["nope@ops.dev"])).unwrap_err();
        assert!(error.contains("invalid scope"), "{error}");
    }

    #[test]
    fn completion_offers_flags_until_the_key() {
        assert_eq!(
            complete(&[], "-"),
            vec!["--scope", "--json", "--help", "-h"]
        );
        assert_eq!(complete(&[], "--j"), vec!["--json"]);
        // key 之后是别名的参数，byk 不补
        assert!(complete(&args(&["dev"]), "-").is_empty());
        assert!(complete(&args(&["--scope", "work@ops", "dev"]), "-").is_empty());
        assert!(complete(&[], "dev").is_empty());
    }
}
