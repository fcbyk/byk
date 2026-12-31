//! `byk -c resolve`：别名解析后的完整信息，供人核对、供编辑器直接执行。
//!
//! 只读：从不运行别名、从不写磁盘。解析结果始终以 JSON 输出。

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
    "byk -c resolve [OPTIONS] [DOMAIN@NAME] <key> [args...]",
    "byk -c resolve [选项] [DOMAIN@NAME] <键> [参数...]",
);

/// 别名解析后的完整信息，供编辑器/插件直接执行。
#[derive(Serialize)]
struct ResolveResponse {
    key: String,
    source: String,
    #[serde(rename = "sourcePath")]
    source_path: Option<PathBuf>,
    /// 顺序执行别名为 `None`，不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    /// 直接执行别名的 argv；shell 别名与顺序执行别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    argv: Option<Vec<String>>,
    /// 顺序执行别名的目标别名路径列表；其他别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    sequence: Option<Vec<String>>,
    cwd: PathBuf,
    paths: Vec<String>,
    /// `normal` / `interactive` / `silent`
    mode: &'static str,
    interactive: bool,
    description: Option<String>,
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// `<key>` 之前补本命令的开关；key 之后全是别名的参数，不归 byk 补。
pub(crate) fn complete(args: &[String], partial: &str) -> Vec<String> {
    if !partial.starts_with('-') || key_present(args) {
        return Vec::new();
    }
    ["--help", "-h"]
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 已经出现过 `<key>` 了吗：`--` 之前只看开关，`--` 之后全是 key。
fn key_present(args: &[String]) -> bool {
    let mut index = 0;
    while let Some(word) = args.get(index) {
        if word == "--" {
            return true;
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

    let (scope, words, end_of_options) = split_args(layout, args)?;
    if !end_of_options && let Some(flag) = words.first().filter(|word| word.starts_with('-')) {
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
        argv: rc.argv,
        sequence: rc.sequence,
        cwd: rc.cwd,
        paths: rc.paths,
        mode: rc.mode.as_str(),
        interactive: rc.mode == Mode::Interactive,
        description: rc.description,
    };

    write_stdout(json::pretty_line(&response)?.as_bytes())
}

/// 拆开本命令的开关与查找词：`--` 只在 key 之前结束选项解析，首词含 `@` 即文件地址。
///
/// 返回 `(scope, words, end_of_options)`；`end_of_options` 为真时 `words` 就是
/// `--` 后面的原文（含可能以 `-` 开头的 key 与别名参数），不再按开关解释，也不识别地址。
fn split_args(
    layout: &PathLayout,
    args: &[String],
) -> Result<(Option<String>, Vec<String>, bool), String> {
    // `--` 只在 key 之前是分隔符：首词处，或紧跟文件地址之后。
    // key 开始之后的 `--` 属于别名的参数，原样传下去。
    if args.first().map(String::as_str) == Some("--") {
        return Ok((None, args[1..].to_vec(), true));
    }
    if args.get(1).map(String::as_str) == Some("--")
        && args.first().is_some_and(|word| word.contains('@'))
    {
        let (scope, _) = split_target(layout, &args[..1])?;
        return Ok((scope, args[2..].to_vec(), true));
    }
    let (scope, words) = split_target(layout, args)?;
    Ok((scope, words, false))
}

/// 首词是文件地址（含 `@`）时换成单文件查找，其余词作为别名路径与参数。
fn split_target(
    layout: &PathLayout,
    args: &[String],
) -> Result<(Option<String>, Vec<String>), String> {
    let Some((first, rest)) = args.split_first() else {
        return Ok((None, Vec::new()));
    };
    if !first.contains('@') {
        return Ok((None, args.to_vec()));
    }
    let Some(file_key) = resolve::parse_scope_value(layout, first) else {
        return Err(resolve::scope_error(layout, first));
    };
    Ok((Some(file_key), rest.to_vec()))
}

fn options() -> Vec<(String, &'static str)> {
    vec![(
        "--help, -h".to_string(),
        tr!("Show this help", "显示此帮助"),
    )]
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
        "  {}  {}\n",
        tr!("DOMAIN@NAME", "DOMAIN@NAME").cyan().bold(),
        tr!(
            "Resolve inside one alias file; the rest is the alias path and args",
            "只在一个别名文件里解析；后面的词是别名路径与参数"
        )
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

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_builtin_resolve")
    }

    #[test]
    fn resolve_needs_a_key() {
        let error = run(&args(&["work@ops"]), &layout()).unwrap_err();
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
    fn scope_option_is_gone() {
        let error = run(&args(&["--scope", "work@ops", "dev"]), &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --scope"), "{error}");
    }

    #[test]
    fn address_first_word_scopes_the_lookup() {
        let layout = layout();
        let (scope, words) = split_target(
            &layout,
            &args(&["work@ops", "dev", "build", "--env", "prod"]),
        )
        .unwrap();
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build", "--env", "prod"]));
    }

    #[test]
    fn plain_words_use_the_merged_space() {
        let layout = layout();
        let (scope, words) = split_target(&layout, &args(&["dev", "build"])).unwrap();
        assert_eq!(scope, None);
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn address_with_an_unknown_domain_is_an_error() {
        let error = split_target(&layout(), &args(&["nope@ops", "dev"])).unwrap_err();
        assert!(error.contains("Unknown domain"), "{error}");
    }

    #[test]
    fn completion_offers_flags_until_the_key() {
        assert_eq!(complete(&[], "-"), vec!["--help", "-h"]);
        assert_eq!(complete(&[], "--h"), vec!["--help"]);
        assert_eq!(complete(&[], "--"), vec!["--help"]);
        // key 之后是别名的参数，byk 不补
        assert!(complete(&args(&["dev"]), "-").is_empty());
        assert!(complete(&args(&["work@ops", "dev"]), "-").is_empty());
        assert!(complete(&args(&["--"]), "-").is_empty());
        assert!(complete(&[], "dev").is_empty());
    }

    #[test]
    fn double_dash_makes_everything_a_key() {
        let (scope, words, end) = split_args(&layout(), &args(&["--", "--json"])).unwrap();
        assert!(end);
        assert_eq!(scope, None);
        assert_eq!(words, args(&["--json"]));
    }

    #[test]
    fn double_dash_keeps_address_before_it() {
        let (scope, words, end) =
            split_args(&layout(), &args(&["work@ops", "--", "--json"])).unwrap();
        assert!(end);
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["--json"]));
    }

    #[test]
    fn double_dash_after_address_leaves_words_literal() {
        let (scope, words, end) =
            split_args(&layout(), &args(&["work@ops", "--", "dev", "build"])).unwrap();
        assert!(end);
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev", "build"]));
    }

    #[test]
    fn double_dash_after_the_key_is_an_alias_argument() {
        let (scope, words, end) = split_args(&layout(), &args(&["dev", "--", "--flag"])).unwrap();
        assert!(!end);
        assert_eq!(scope, None);
        assert_eq!(words, args(&["dev", "--", "--flag"]));
    }

    #[test]
    fn double_dash_alone_has_no_key() {
        let (_, words, end) = split_args(&layout(), &args(&["--"])).unwrap();
        assert!(end);
        assert!(words.is_empty());
    }

    #[test]
    fn without_double_dash_flags_are_still_interpreted() {
        let (scope, words, end) = split_args(&layout(), &args(&["work@ops", "dev"])).unwrap();
        assert!(!end);
        assert_eq!(scope.as_deref(), Some("work@ops"));
        assert_eq!(words, args(&["dev"]));
    }

    #[test]
    fn double_dash_bypasses_the_unknown_option_guard() {
        // `--json` 可能真是一条别名（命中）或查无此名（报错），两种情况都不该是「未知选项」。
        match run(&args(&["--", "--json"]), &layout()) {
            Ok(()) => {}
            Err(message) => assert!(!message.contains("Unknown option"), "{message}"),
        }
    }
}
