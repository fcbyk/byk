//! `cli.paths`：打印 byk 持久化 CLI 数据的目录和文件，参数校验后转发到内置 paths 实现。

use super::params::{Param, Parsed};
use crate::builtin::paths as imp;
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

pub(super) const PARAMS: &[Param] = &[Param::with_default("format", "text | json", "text")];

/// `format`：`text`（默认）输出文本，`json` 输出 JSON；只含 CLI 三个位置。
pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let json = parse_format(parsed.value("format"))?;
    imp::report(json, layout)?;
    Ok(Outcome::Done)
}

fn parse_format(format: &str) -> Result<bool, String> {
    match format {
        "text" => Ok(false),
        "json" => Ok(true),
        other => Err(trf!(
            "paths takes text or json for format, got {:?}",
            "paths 的 format 只接受 text 或 json，得到 {:?}",
            other
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-paths-test"),
            std::env::temp_dir().join("byk-object-paths-alias"),
        )
    }

    fn call(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed = crate::object::params::parse("cli.paths", PARAMS, &args(values))?;
        run(&parsed, layout)
    }

    #[test]
    fn format_defaults_to_text_and_accepts_only_text_or_json() {
        let parsed = crate::object::params::parse("cli.paths", PARAMS, &args(&[])).unwrap();
        assert_eq!(parsed.value("format"), "text");
        let parsed =
            crate::object::params::parse("cli.paths", PARAMS, &args(&["format=json"])).unwrap();
        assert_eq!(parsed.value("format"), "json");

        assert!(!parse_format("text").unwrap());
        assert!(parse_format("json").unwrap());
        assert_eq!(
            parse_format("yaml").unwrap_err(),
            "paths takes text or json for format, got \"yaml\""
        );
        assert_eq!(
            parse_format("-h").unwrap_err(),
            "paths takes text or json for format, got \"-h\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        let error = crate::object::params::parse("cli.paths", PARAMS, &args(&["json", "x"]))
            .err()
            .unwrap();
        assert_eq!(
            error,
            "cli.paths takes at most 1 argument (format), got extra \"x\""
        );
    }

    #[test]
    fn text_and_json_modes_succeed() {
        let layout = layout();
        assert!(matches!(call(&[], &layout), Ok(Outcome::Done)));
        assert!(matches!(call(&["json"], &layout), Ok(Outcome::Done)));
    }
}
