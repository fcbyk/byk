//! `cli.alias.preview`：按 `byk <args>` 的入口算出会执行什么，但不执行。
//!
//! 参数与 `byk <args>` 相同（开头的 `cli.main` 前缀会被剥掉）；只有合并空间的别名路由
//! 会解析，帮助、版本、未知选项与对象路径一律输出 JSON 字符串 `"not an alias"`。
//! JSON 字段契约与 `alias.resolve` 共用，命令 / cwd / PATH 的算法与真正执行共用
//! `execution::prepare`，所以预览结果与执行一致。

use super::params::{Param, Parsed};
use crate::cli::{Cli, Route};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::resolve::{GroupView, LookupFailure};
use crate::utils::io::write_stdout;

pub(super) const PARAMS: &[Param] = &[Param::rest("args", "string[]")];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let text = preview_text(parsed.rest(), layout)?;
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

fn preview_text(args: &[String], layout: &PathLayout) -> Result<String, String> {
    // 与顶层别名路由同一道锁门禁：锁不一致时预览也拦下，免得输出一条实际跑不了的命令。
    let base = layout.alias_dir();
    let check = crate::integrity::check_dir(&base);
    if let Some(message) = crate::integrity::report::route_block(&check, &base) {
        return Err(message);
    }

    let cli = Cli::parse_from(super::strip_main_prefix(args));
    match &cli.route {
        Route::Alias { words } => match crate::resolve::lookup(layout, words) {
            Ok(hit) => super::resolve::response_json(&hit),
            Err(failure) => super::resolve::json_string(&failure_message(layout, words, failure)),
        },
        _ => super::resolve::json_string("not an alias"),
    }
}

/// 合并空间查找停在分组时按 `Group` 文案收尾，与 `alias.resolve` 的文件作用域一致。
fn failure_message(layout: &PathLayout, words: &[String], failure: LookupFailure) -> String {
    if let LookupFailure::AliasNotFound { .. } = &failure
        && let Some(GroupView { path, children }) = crate::resolve::lookup_group(layout, words)
    {
        return LookupFailure::Group { path, children }.message();
    }
    failure.message()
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
            r#"{"dev": {"build": "echo hi"}, "greet": "echo {name}"}"#,
        )
        .unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), alias)
    }

    fn preview_ok(layout: &PathLayout, values: &[&str]) -> String {
        preview_text(&args(values), layout).unwrap()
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
            assert_eq!(
                preview_ok(&layout, values),
                "\"not an alias\"\n",
                "{values:?}"
            );
        }
    }

    #[test]
    fn merged_alias_hit_prints_the_resolve_json() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_ok(&layout, &["dev", "build"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["key"], "dev.build");
        assert_eq!(value["command"], "echo hi");
        assert_eq!(value["mode"], "normal");
        assert!(
            value["sourcePath"]
                .as_str()
                .unwrap()
                .ends_with("hello.byk.json")
        );
    }

    #[test]
    fn placeholder_arguments_are_resolved() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_ok(&layout, &["greet", "name", "Alice"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["command"], "echo Alice");
    }

    #[test]
    fn alias_miss_is_a_json_string() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_ok(&layout, &["nope"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let message = value.as_str().expect("a JSON string");
        assert!(message.contains("Alias not found"), "{message}");
    }

    #[test]
    fn group_is_reported_as_not_executable() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_ok(&layout, &["dev"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value.as_str(), Some("Not an executable alias (group): dev"));
    }

    #[test]
    fn strips_leading_cli_main_before_parsing() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let direct = preview_ok(&layout, &["dev", "build"]);

        for prefix in [
            &["cli.main"][..],
            &["cli.main", "cli.main"][..],
            &["c.ma"][..],
            &["cli.m"][..],
        ] {
            let mut values: Vec<&str> = prefix.to_vec();
            values.extend(["dev", "build"]);
            assert_eq!(preview_ok(&layout, &values), direct, "{values:?}");
        }

        // 只有 cli.main：剥完为空 → 裸调用 → 不是别名。
        assert_eq!(preview_ok(&layout, &["cli.main"]), "\"not an alias\"\n");
    }

    #[test]
    fn preview_help_is_rendered_under_the_alias_object() {
        let text = strip_ansi(&super::super::help::render(&super::super::ALIAS));
        assert!(text.contains("alias.preview(...args: string[])"), "{text}");
        assert!(
            text.contains("# Resolve what byk <args> would run, without running it"),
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
