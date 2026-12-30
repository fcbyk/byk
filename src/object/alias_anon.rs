//! `cli.alias.anon`：运行别名基础目录下匿名文件里的别名。
//!
//! 等价于 `alias.run <base>/.byk.json [args...]`，参数原样转发。

use super::params::{Param, Parsed};
use crate::model::PathLayout;
use crate::outcome::CommandResult;

pub(super) const PARAMS: &[Param] = &[Param::rest("args", "string[]")];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let path = crate::file::io::path::target_path(&layout.alias_dir(), "");
    super::alias_run::run_file_at(&path, parsed.rest(), layout, "alias.anon")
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
        crate::object::params::parse("alias.anon", PARAMS, &args(values)).unwrap()
    }

    #[test]
    fn rest_arguments_are_kept_verbatim() {
        let parsed = parse(&["dev", "build", "--env", "prod"]);
        assert_eq!(parsed.rest(), &args(&["dev", "build", "--env", "prod"]));
    }

    #[test]
    fn missing_anonymous_file_reports_base_path() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let error = run(&parse(&["build"]), &layout).err().unwrap();
        assert!(error.starts_with("Alias file not found:"), "{error}");
        assert!(error.contains(".byk.json"), "{error}");
    }

    #[test]
    fn a_locked_base_directory_blocks_execution() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = layout.alias_dir().join(".byk.json");
        fs::write(&file, r#"{"build":"echo hi"}"#).unwrap();
        crate::integrity::lock::lock(&layout.alias_dir()).unwrap();

        // 用不存在的别名让门禁通过后停在查找阶段，避免测试进程真的执行 exec。
        let passed_gate = run(&parse(&["missing"]), &layout).err().unwrap();
        assert!(
            !passed_gate.contains("Alias execution blocked"),
            "{passed_gate}"
        );

        fs::write(&file, r#"{"build":"echo changed"}"#).unwrap();
        let error = run(&parse(&["build"]), &layout).err().unwrap();
        assert!(error.contains("Alias execution blocked"), "{error}");
    }
}
