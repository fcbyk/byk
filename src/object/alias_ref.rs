//! `cli.alias.ref`：按文件名主干引用别名基础目录里的别名文件。
//!
//! `alias.ref.<name>` 运行 `<base>/<name>.byk.json`，`alias.ref` 运行匿名文件
//! `<base>/.byk.json`；参数原样转发，执行路径与 `alias.run <文件路径>` 相同。

use super::params::{Param, Parsed};
use crate::model::PathLayout;
use crate::outcome::CommandResult;

pub(super) const PARAMS: &[Param] = &[Param::rest("args", "string[]")];

/// `alias.ref [args...]`：运行匿名文件。
pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    run_stem("", parsed.rest(), layout)
}

/// 运行 base 目录下指定 stem 的别名文件；`stem` 为空表示匿名文件。
pub(super) fn run_stem(stem: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    let path = crate::file::io::path::target_path(&layout.alias_dir(), stem);
    super::alias_run::run_file_at(&path, args, layout)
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
        let alias_dir = temp.path().join("alias");
        fs::create_dir_all(&alias_dir).unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), alias_dir)
    }

    fn parse(values: &[&str]) -> Parsed {
        crate::object::params::parse("alias.ref", PARAMS, &args(values)).unwrap()
    }

    #[test]
    fn rest_arguments_are_kept_verbatim() {
        let parsed = parse(&["dev", "build", "--env", "prod"]);
        assert_eq!(parsed.rest(), &args(&["dev", "build", "--env", "prod"]));
    }

    #[test]
    fn anonymous_ref_requires_the_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let error = run(&parse(&["build"]), &layout).err().unwrap();
        assert!(error.starts_with("Alias file not found:"), "{error}");
        assert!(error.contains(".byk.json"), "{error}");
    }

    #[test]
    fn named_ref_requires_the_named_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let error = run_stem("nope", &args(&["build"]), &layout).err().unwrap();
        assert!(error.starts_with("Alias file not found:"), "{error}");
        assert!(error.contains("nope.byk.json"), "{error}");
    }

    #[test]
    fn a_locked_base_directory_blocks_execution() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = layout.alias_dir().join("ops.byk.json");
        fs::write(&file, r#"{"build":"echo hi"}"#).unwrap();
        crate::integrity::lock::lock(&layout.alias_dir()).unwrap();

        // 用不存在的别名让门禁通过后停在查找阶段，避免测试进程真的执行 exec。
        let passed_gate = run_stem("ops", &args(&["missing"]), &layout).err().unwrap();
        assert!(
            !passed_gate.contains("Alias execution blocked"),
            "{passed_gate}"
        );

        fs::write(&file, r#"{"build":"echo changed"}"#).unwrap();
        let error = run_stem("ops", &args(&["build"]), &layout).err().unwrap();
        assert!(error.contains("Alias execution blocked"), "{error}");
    }
}
