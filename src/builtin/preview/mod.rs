//! `byk .preview`：按 `byk <args>` 的入口算出会执行什么，但不执行。
//!
//! 参数与 `byk <args>` 完全相同：走同一个顶层解析与路由，只解析别名路由
//! （合并空间或文件地址）；帮助、版本、未知选项、内置命令与文件方法一律输出
//! JSON 字符串 `"not an alias"`。查找失败也是 JSON 字符串，只有哈希锁拦截
//! 与真正执行一样以退出码 1 报错。

use std::path::PathBuf;

use serde::Serialize;

use crate::cli::{Cli, Route};
use crate::execution;
use crate::integrity;
use crate::model::{Mode, PathLayout, build_file_key};
use crate::resolve;
use crate::utils::io::write_stdout;
use crate::utils::json;

/// 别名解析后的完整信息，供编辑器/插件直接执行。
#[derive(Serialize)]
struct PreviewResponse {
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
    /// 来源文件带 `--untrust`：命令字段被省略，调用方必须交回终端 byk 确认
    untrusted: bool,
    description: Option<String>,
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let text = preview_text(args, layout)?;
    write_stdout(text.as_bytes())
}

fn preview_text(args: &[String], layout: &PathLayout) -> Result<String, String> {
    let cli = Cli::parse_from(args);
    match &cli.route {
        Route::Alias { words } => {
            let check = integrity::check_full(layout);
            if let Some(message) = integrity::report::route_block(&check) {
                return Err(message);
            }
            if words.is_empty() {
                return json::pretty_line(&"not an alias");
            }
            match resolve::lookup(layout, words) {
                Ok(hit) => response_json(&hit),
                Err(failure) => json::pretty_line(&merged_failure_message(layout, words, failure)),
            }
        }
        Route::Scope {
            file,
            method: None,
            args,
        } => {
            let Some((scope, stem)) = resolve::parse_scope(layout, file) else {
                return json::pretty_line(&resolve::scope_error(layout, file));
            };
            let check = integrity::check_scope(layout, &scope, &stem);
            if let Some(message) = integrity::report::scope_block(&check) {
                return Err(message);
            }
            if args.is_empty() {
                return json::pretty_line(&"not an alias");
            }
            let file_key = build_file_key(&stem, &scope);
            match resolve::lookup_scoped(layout, &file_key, args) {
                Ok(hit) => response_json(&hit),
                Err(failure) => json::pretty_line(&failure.message()),
            }
        }
        _ => json::pretty_line(&"not an alias"),
    }
}

fn response_json(hit: &resolve::LookupMatch) -> Result<String, String> {
    let rc: execution::ResolvedCommand = execution::prepare(&hit.resolved, &hit.remaining);
    let untrusted = hit.resolved.untrusted;
    // 不可信文件忽略自身 mode；并且不输出可直接交给子进程的 command / argv / sequence，
    // 否则编辑器或 AI 调用方执行这些字段就绕过了确认门禁
    let (command, argv, sequence, mode, interactive) = if untrusted {
        (None, None, None, "interactive", true)
    } else {
        (
            rc.command.clone(),
            rc.argv.clone(),
            rc.sequence.clone(),
            rc.mode.as_str(),
            rc.mode == Mode::Interactive,
        )
    };
    let response = PreviewResponse {
        key: hit.key.clone(),
        source: hit.resolved.source.clone(),
        source_path: hit.resolved.source_path.clone(),
        command,
        argv,
        sequence,
        cwd: rc.cwd,
        paths: rc.paths,
        mode,
        interactive,
        untrusted,
        description: rc.description,
    };
    json::pretty_line(&response)
}

/// 合并空间停在分组时按 `Group` 文案收尾。
fn merged_failure_message(
    layout: &PathLayout,
    words: &[String],
    failure: resolve::LookupFailure,
) -> String {
    if let resolve::LookupFailure::AliasNotFound { .. } = &failure
        && let Some(group) = resolve::lookup_group(layout, words)
    {
        return resolve::LookupFailure::Group {
            path: group.path,
            children: group.children,
        }
        .message();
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
        fs::create_dir_all(temp.path().join("alias").join(".cli")).unwrap();
        let alias = temp.path().join("alias");
        fs::create_dir_all(&alias).unwrap();
        fs::write(
            alias.join("hello.byk.json"),
            r#"{"dev": {"build": "echo hi"}, "greet": "echo {name}"}"#,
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
            &[".check"][..],
            &["alias@hello.set"][..],
            &["alias@hello"][..],
            &["--"][..],
        ] {
            assert_eq!(
                preview_text(&args(values), &layout).unwrap(),
                "\"not an alias\"\n",
                "{values:?}"
            );
        }
    }

    #[test]
    fn merged_alias_hit_prints_the_response_json() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_text(&args(&["dev", "build"]), &layout).unwrap();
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
    fn scoped_alias_hit_prints_the_response_json() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_text(&args(&["alias@hello", "dev", "build"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["key"], "dev.build");
        assert_eq!(value["source"], "alias@hello");
        assert_eq!(value["command"], "echo hi");
    }

    #[test]
    fn placeholder_arguments_are_resolved() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_text(&args(&["greet", "name", "Alice"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["command"], "echo Alice");
    }

    #[test]
    fn alias_miss_is_a_json_string() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_text(&args(&["nope"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let message = value.as_str().expect("a JSON string");
        assert!(message.contains("Alias not found"), "{message}");
    }

    #[test]
    fn group_is_reported_as_not_executable() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = preview_text(&args(&["dev"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value.as_str(), Some("Not an executable alias (group): dev"));
    }

    #[test]
    fn dash_prefixed_alias_needs_the_top_level_terminator() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::write(
            layout.alias_dir().join("dash.byk.json"),
            r#"{"-deploy": "echo deploy"}"#,
        )
        .unwrap();

        let text = preview_text(&args(&["--", "-deploy"]), &layout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["command"], "echo deploy");
    }
}
