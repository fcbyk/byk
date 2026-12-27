//! `cli.alias.file`：编辑别名文件，参数原样转发给 `builtin::file::run`。
//!
//! 目标、动词与选项都由 `file` 自己解析；帮助页与提示统一使用 `byk alias.file` 写法。

use super::params::{Param, Parsed};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

pub(super) const PARAMS: &[Param] = &[Param::rest("args", "string[]")];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    crate::builtin::file::run(parsed.rest(), layout)?;
    Ok(Outcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-file-test"),
            std::env::temp_dir().join("byk-object-file-alias"),
        )
    }

    #[test]
    fn arguments_are_forwarded_verbatim() {
        let values = args(&[
            "work@ops",
            "set",
            "build",
            "--cmd",
            "echo hi",
            "--mode",
            "silent",
        ]);
        let parsed =
            crate::object::params::parse("cli.alias.file", PARAMS, &values).unwrap();
        assert_eq!(parsed.rest(), &values);
    }

    #[test]
    fn invalid_invocation_propagates_the_file_error() {
        let parsed = crate::object::params::parse(
            "cli.alias.file",
            PARAMS,
            &args(&["--bogus"]),
        )
        .unwrap();
        assert!(run(&parsed, &layout()).is_err());
    }
}
