//! `cli.alias.resolve`：解析一个别名文件里的别名，只输出 JSON，不执行。
//!
//! 首个参数是别名文件路径（可省略 `.byk.json`，目录取目录下的 `.byk.json`），
//! 其余参数是别名路径与参数，按单文件作用域查找。

use serde::Serialize;

use super::params::{Param, Parsed};
use crate::execution;
use crate::model::{Mode, PathLayout};
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;
use crate::utils::json;
use crate::utils::path::display_path;

pub(super) const PARAMS: &[Param] = &[
    Param::required("path", "string"),
    Param::rest("args", "string[]"),
];

/// 解析目标文件里的别名并输出 JSON 结果；路径错误直接报错，命中失败输出 JSON 字符串。
pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let text = resolve_text(parsed.value("path"), parsed.rest(), layout)?;
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

fn resolve_text(path_spec: &str, args: &[String], layout: &PathLayout) -> Result<String, String> {
    let path =
        crate::resolve::locate_alias_file(path_spec).map_err(|error| error.alias_message())?;
    let entry = format!("alias.run {}", display_path(&path));
    match crate::resolve::lookup_file_path(layout, &path, args, &entry) {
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
    source_path: Option<std::path::PathBuf>,
    /// 顺序执行别名为 `None`，不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    /// 直接执行别名的 argv；shell 别名与顺序执行别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    argv: Option<Vec<String>>,
    /// 顺序执行别名的目标别名路径列表；其他别名不输出该字段
    #[serde(skip_serializing_if = "Option::is_none")]
    sequence: Option<Vec<String>>,
    cwd: std::path::PathBuf,
    paths: Vec<String>,
    /// `normal` / `interactive` / `silent`
    mode: &'static str,
    interactive: bool,
    description: Option<String>,
}

/// 把一次命中的解析结果渲染成 JSON；`alias.preview` 复用同一份字段契约。
pub(super) fn response_json(hit: &crate::resolve::LookupMatch) -> Result<String, String> {
    let rc: execution::ResolvedCommand = execution::prepare(&hit.resolved, &hit.remaining);

    let source = hit
        .resolved
        .source_path
        .as_deref()
        .map(display_path)
        .unwrap_or_default();
    let response = ResolveResponse {
        key: hit.key.clone(),
        source,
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

/// 把一段文本按 JSON 字符串输出（带引号与转义）；`alias.preview` 共用。
pub(super) fn json_string(text: &str) -> Result<String, String> {
    json::pretty_line(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::path::display_path;
    use std::fs;
    use std::path::PathBuf;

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

    fn resolve_ok(layout: &PathLayout, values: &[&str]) -> String {
        let parsed =
            crate::object::params::parse("cli.alias.resolve", PARAMS, &args(values)).unwrap();
        resolve_text(parsed.value("path"), parsed.rest(), layout).unwrap()
    }

    fn file(temp: &tempfile::TempDir, name: &str) -> PathBuf {
        temp.path().join("alias").join(name)
    }

    #[test]
    fn path_requires_a_value_and_rest_is_positional() {
        let error = crate::object::params::parse("cli.alias.resolve", PARAMS, &args(&[]))
            .err()
            .unwrap();
        assert_eq!(
            error,
            "cli.alias.resolve is missing required parameters: path"
        );

        let parsed = crate::object::params::parse(
            "cli.alias.resolve",
            PARAMS,
            &args(&["ops", "dev", "--mode", "silent"]),
        )
        .unwrap();
        assert_eq!(parsed.value("path"), "ops");
        assert_eq!(parsed.rest(), &args(&["dev", "--mode", "silent"]));
    }

    #[test]
    fn resolves_explicit_and_suffixless_paths() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let explicit = file(&temp, "hello.byk.json");

        for path in [
            explicit.to_str().unwrap().to_string(),
            temp.path()
                .join("alias")
                .join("hello")
                .to_str()
                .unwrap()
                .to_string(),
        ] {
            let text = resolve_ok(&layout, &[&path, "dev", "build"]);
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(value["key"], "dev.build");
            assert_eq!(value["source"], display_path(&explicit));
            assert_eq!(value["command"], "echo hi");
        }
    }

    #[test]
    fn directory_path_reads_its_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let dir = temp.path().join("proj");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".byk.json"), r#"{"build": "echo root"}"#).unwrap();

        let text = resolve_ok(&layout, &[dir.to_str().unwrap(), "build"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["key"], "build");
        assert_eq!(value["command"], "echo root");
        assert_eq!(value["source"], display_path(&dir.join(".byk.json")));
    }

    #[test]
    fn placeholder_arguments_are_resolved() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let path = temp.path().join("greet.byk.json");
        fs::write(&path, r#"{"greet": "echo {name}"}"#).unwrap();

        let text = resolve_ok(&layout, &[path.to_str().unwrap(), "greet", "name", "Alice"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["command"], "echo Alice");
    }

    #[test]
    fn group_and_alias_misses_are_json_strings() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let explicit = file(&temp, "hello.byk.json");

        let group: serde_json::Value =
            serde_json::from_str(&resolve_ok(&layout, &[explicit.to_str().unwrap(), "dev"]))
                .unwrap();
        assert!(group.as_str().unwrap().contains("Not an executable alias"));

        let miss: serde_json::Value =
            serde_json::from_str(&resolve_ok(&layout, &[explicit.to_str().unwrap(), "nope"]))
                .unwrap();
        let message = miss.as_str().unwrap();
        assert!(message.contains("Alias not found in"), "{message}");
        assert!(message.contains("hello.byk.json"), "{message}");
    }

    #[test]
    fn missing_and_empty_paths_are_command_errors() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let parsed =
            crate::object::params::parse("cli.alias.resolve", PARAMS, &args(&[""])).unwrap();
        assert_eq!(
            resolve_text(parsed.value("path"), parsed.rest(), &layout).unwrap_err(),
            "alias file path must not be empty"
        );

        let missing = temp.path().join("missing.byk.json");
        let parsed = crate::object::params::parse(
            "cli.alias.resolve",
            PARAMS,
            &args(&[missing.to_str().unwrap()]),
        )
        .unwrap();
        let error = resolve_text(parsed.value("path"), parsed.rest(), &layout).unwrap_err();
        assert!(error.starts_with("alias file not found:"), "{error}");
        assert!(error.contains(&missing.display().to_string()), "{error}");
    }

    #[test]
    fn non_alias_file_reports_load_failure() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let notes = temp.path().join("notes.txt");
        fs::write(&notes, r#"{"build": "echo hi"}"#).unwrap();

        let text = resolve_ok(&layout, &[notes.to_str().unwrap(), "build"]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let message = value.as_str().unwrap();
        assert!(message.contains("not an alias file"), "{message}");
    }

    #[test]
    fn resolve_help_is_rendered_under_the_alias_object() {
        let text = strip_ansi(&super::super::help::render(&super::super::ALIAS));
        assert!(
            text.contains("alias.resolve(path: string, ...args: string[])"),
            "{text}"
        );
        assert!(!text.contains("legacyResolve"), "{text}");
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
