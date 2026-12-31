//! `cli.alias.run`：在一个别名文件里运行别名。
//!
//! `path` 是别名文件路径（可省略 `.byk.json`，目录取目录下的 `.byk.json`），后面的词是
//! 别名路径与参数；运行前对目标文件所在目录做完整性检查，锁坏时拦截执行。

use super::params::{Param, Parsed};
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::CommandResult;
use crate::utils::path::display_path;

pub(super) const PARAMS: &[Param] = &[
    Param::required("path", "string"),
    Param::rest("args", "string[]"),
];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let path = crate::resolve::locate_alias_file(parsed.value("path"))
        .map_err(|error| error.alias_message())?;
    let entry = format!("alias.run {}", display_path(&path));
    run_file_at(&path, parsed.rest(), layout, &entry)
}

/// 按已定位的文件路径执行：锁门禁与文件级查找共用一份实现，`ref` 与 `alias.anon` 也走这里。
/// `entry` 是入口写法（`alias.run <路径>` / `ref.<name>` / `alias.anon`），用于分组页与建议。
pub(super) fn run_file_at(
    path: &std::path::Path,
    args: &[String],
    layout: &PathLayout,
    entry: &str,
) -> CommandResult {
    if !path.is_file() {
        return Err(trf!(
            "Alias file not found: {}",
            "找不到别名文件：{}",
            display_path(path)
        ));
    }

    // 与顶层别名路由同一道执行门禁：锁只按目录判断，目标文件所在目录被锁且不一致就拦截。
    if let Some(dir) = path.parent() {
        let check = crate::integrity::check_dir(dir);
        if let Some(message) = crate::integrity::report::route_block(&check, dir) {
            return Err(message);
        }
    }

    crate::alias::run_file_path(path, args, layout, entry)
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
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn parse(values: &[&str]) -> Result<Parsed, String> {
        crate::object::params::parse("cli.alias.run", PARAMS, &args(values))
    }

    #[test]
    fn path_is_required_and_rest_is_positional_only() {
        assert_eq!(
            parse(&[]).err(),
            Some("cli.alias.run is missing required parameters: path".to_string())
        );

        let parsed = parse(&["ops", "build", "--env", "prod"]).unwrap();
        assert_eq!(parsed.value("path"), "ops");
        assert_eq!(parsed.rest(), &args(&["build", "--env", "prod"]));
    }

    #[test]
    fn missing_file_reports_the_alias_file_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = run(&parse(&["nope", "build"]).unwrap(), &layout(&temp))
            .err()
            .unwrap();
        assert!(error.starts_with("alias file not found:"), "{error}");
        assert!(error.contains("nope"), "{error}");
    }

    #[test]
    fn empty_path_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let error = run(&parse(&[""]).unwrap(), &layout(&temp)).err().unwrap();
        assert_eq!(error, "alias file path must not be empty");
    }

    #[test]
    fn a_locked_target_directory_blocks_execution() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("proj");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ops.byk.json");
        fs::write(&file, r#"{"build":"echo hi"}"#).unwrap();
        crate::integrity::lock::lock(&dir).unwrap();

        // 用不存在的别名让门禁通过后停在查找阶段，避免测试进程真的执行 exec。
        let parsed = parse(&[file.to_str().unwrap(), "missing"]).unwrap();
        let passed_gate = run(&parsed, &layout(&temp)).err().unwrap();
        assert!(
            !passed_gate.contains("Alias execution blocked"),
            "{passed_gate}"
        );

        fs::write(&file, r#"{"build":"echo changed"}"#).unwrap();
        let error = run(&parsed, &layout(&temp)).err().unwrap();
        assert!(error.contains("Alias execution blocked"), "{error}");
        assert!(
            error.contains(&format!("byk alias.hash.update {}", dir.display())),
            "{error}"
        );
    }
}
