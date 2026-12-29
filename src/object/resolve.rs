//! `cli.alias.resolve` / `cli.alias.legacyResolve`：只解析不执行，结果以 JSON 输出。
//!
//! `cli.alias.resolve` 的参数与 `byk <args>` 相同（走主语法）；`cli.alias.legacyResolve` 只处理
//! 旧式点号文件寻址 `DOMAIN@NAME.alias.path`。命中别名时输出与 `alias.resolve` 相同的
//! 详细 JSON，其余情况输出单个 JSON 字符串。

use std::path::PathBuf;

use serde::Serialize;

use super::params::{Param, Parsed};
use crate::cli::{Cli, Route};
use crate::execution;
use crate::i18n::{tr, trf};
use crate::model::{Mode, PathLayout};
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;
use crate::utils::json;

pub(super) const PARAMS: &[Param] = &[Param::rest("args", "string[]")];

/// 解析 `byk <args>` 会走哪条路由：命中别名输出解析结果，其余输出 `"not an alias"`。
pub(super) fn resolve(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let text = resolve_text(parsed.rest(), layout)?;
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

/// 只解析旧式点号文件寻址：首词形如 `work@other.dev.build`，其余词是别名参数。
pub(super) fn legacy_resolve(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let text = legacy_resolve_text(parsed.rest(), layout)?;
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

fn resolve_text(args: &[String], layout: &PathLayout) -> Result<String, String> {
    let args = super::strip_main_prefix(args);
    let cli = Cli::parse_from(args);
    match &cli.route {
        Route::Alias { words } => alias_result(layout, None, words),
        _ => json_string("not an alias"),
    }
}

fn legacy_resolve_text(args: &[String], layout: &PathLayout) -> Result<String, String> {
    let Some(first) = args.first() else {
        return Err(tr!("missing <key>", "缺少 <键>").to_string());
    };
    let Some((head, tail)) = first.split_once('.') else {
        return Err(trf!(
            "invalid legacy key: {} (expected DOMAIN@NAME.path)",
            "无效旧式键：{}（应为 DOMAIN@NAME.path）",
            first
        ));
    };
    let Some(address) = crate::resolve::parse_file_address(layout, head) else {
        return Err(trf!(
            "invalid scope: {} (expected DOMAIN@NAME)",
            "无效作用域：{}（应为 DOMAIN@NAME）",
            head
        ));
    };
    let mut words: Vec<String> = tail.split('.').map(str::to_string).collect();
    words.extend_from_slice(&args[1..]);
    alias_result(layout, Some(&address), &words)
}

fn alias_result(
    layout: &PathLayout,
    address: Option<&crate::resolve::FileAddress>,
    words: &[String],
) -> Result<String, String> {
    let hit = match address {
        Some(address) => crate::resolve::lookup_file(layout, address, words),
        None => crate::resolve::lookup(layout, words),
    };
    match hit {
        Ok(hit) => response_json(&hit),
        Err(failure) => json_string(&failure.message()),
    }
}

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

/// 把一次命中的解析结果渲染成 JSON；`cli.alias.resolve` 与 `legacyResolve` 共用同一份契约。
fn response_json(hit: &crate::resolve::LookupMatch) -> Result<String, String> {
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

    json::pretty_line(&response)
}

/// 把一段文本按 JSON 字符串输出（带引号与转义）。
fn json_string(text: &str) -> Result<String, String> {
    json::pretty_line(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        let alias = temp.path().join("alias");
        fs::create_dir_all(&alias).unwrap();
        fs::write(
            alias.join("hello.byk.json"),
            r#"{"dev": {"build": "echo hi"}}"#,
        )
        .unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), alias)
    }

    #[test]
    fn non_alias_routes_print_a_json_string() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        for values in [
            &[][..],
            &["-h"][..],
            &["-V"][..],
            &["--nope"][..],
            &["cli.help"][..],
        ] {
            let text = resolve_text(&args(values), &layout).unwrap();
            assert_eq!(text, "\"not an alias\"\n", "{values:?}");
        }
    }

    #[test]
    fn merged_alias_hit_prints_the_resolve_json() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = resolve_text(&args(&["dev", "build"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["key"], "dev.build");
        assert_eq!(value["source"], "alias@hello");
        assert_eq!(value["command"], "echo hi");
    }

    #[test]
    fn alias_miss_is_a_json_string() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = resolve_text(&args(&["nope"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let message = value.as_str().expect("a JSON string");
        assert!(message.contains("Alias not found"), "{message}");

        // 全局 `--scope` 已撤：首词 `--scope` 不再是作用域路由。
        let text =
            resolve_text(&args(&["--scope", "alias@hello", "dev", "build"]), &layout).unwrap();
        assert_eq!(text, "\"not an alias\"\n");
    }

    #[test]
    fn legacy_dotted_key_hits_and_returns_the_resolve_json() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = legacy_resolve_text(&args(&["alias@hello.dev.build"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["key"], "dev.build");
        assert_eq!(value["source"], "alias@hello");
        assert_eq!(value["command"], "echo hi");
    }

    #[test]
    fn legacy_miss_is_a_json_string() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = legacy_resolve_text(&args(&["alias@hello.dev.nope"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let message = value.as_str().expect("a JSON string");
        assert!(
            message.contains("Alias not found in alias@hello"),
            "{message}"
        );
    }

    #[test]
    fn legacy_rejects_missing_keys_and_bad_scopes() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            legacy_resolve_text(&args(&[]), &layout).err(),
            Some("missing <key>".to_string())
        );
        assert_eq!(
            legacy_resolve_text(&args(&["alias@hello"]), &layout).err(),
            Some("invalid legacy key: alias@hello (expected DOMAIN@NAME.path)".to_string())
        );
        assert_eq!(
            legacy_resolve_text(&args(&["dev.build"]), &layout).err(),
            Some("invalid scope: dev (expected DOMAIN@NAME)".to_string())
        );
        assert_eq!(
            legacy_resolve_text(&args(&["nope@ops.dev"]), &layout).err(),
            Some("invalid scope: nope@ops (expected DOMAIN@NAME)".to_string())
        );
    }

    #[test]
    fn resolve_strips_leading_cli_main_before_parsing() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let direct = resolve_text(&args(&["dev", "build"]), &layout).unwrap();

        for prefix in [
            &["cli.main"][..],
            &["cli.main", "cli.main"][..],
            &["c.ma"][..],
            &["cli.m"][..],
        ] {
            let mut values: Vec<&str> = prefix.to_vec();
            values.extend(["dev", "build"]);
            assert_eq!(
                resolve_text(&args(&values), &layout).unwrap(),
                direct,
                "{values:?}"
            );
        }

        // 只有 cli.main：剥完为空 → 主函数裸调用 → 不是别名。
        assert_eq!(
            resolve_text(&args(&["cli.main"]), &layout).unwrap(),
            "\"not an alias\"\n"
        );
    }

    #[test]
    fn resolve_help_is_rendered_under_the_alias_object() {
        let text = strip_ansi(&super::super::help::render(&super::super::ALIAS));
        assert!(text.contains("alias.resolve(...args: string[])"), "{text}");
        assert!(
            text.contains("alias.legacyResolve(...args: string[])"),
            "{text}"
        );
        assert!(
            text.contains("# Takes the same arguments as byk <args>; prints the resolution result when an alias matches"),
            "{text}"
        );
    }

    fn strip_ansi(text: &str) -> String {
        let mut output = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                output.push(c);
            }
        }
        output
    }
}
