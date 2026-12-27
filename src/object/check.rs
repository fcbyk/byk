//! `cli.alias.check`：检查别名文件的问题，参数校验后转发到共享核心。

use super::params::{Param, Parsed};
use crate::builtin::check as imp;
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

pub(super) const PARAMS: &[Param] = &[Param::with_default("format", "text | json", "text")];

/// `format`：`text`（默认）输出文本报告，`json` 输出 JSON 报告；退出码透传 check。
pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let json = parse_format(parsed.value("format"))?;
    let code = imp::report(json, layout)?;
    Ok(Outcome::from_code(code))
}

fn parse_format(format: &str) -> Result<bool, String> {
    match format {
        "text" => Ok(false),
        "json" => Ok(true),
        other => Err(trf!(
            "alias.check takes text or json for format, got {:?}",
            "alias.check 的 format 只接受 text 或 json，得到 {:?}",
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

    fn call(values: &[&str], layout: &PathLayout) -> CommandResult {
        let parsed = crate::object::params::parse("cli.alias.check", PARAMS, &args(values))?;
        run(&parsed, layout)
    }

    #[test]
    fn format_defaults_to_text_and_accepts_only_text_or_json() {
        let parsed = crate::object::params::parse("cli.alias.check", PARAMS, &args(&[])).unwrap();
        assert_eq!(parsed.value("format"), "text");
        let parsed =
            crate::object::params::parse("cli.alias.check", PARAMS, &args(&["format=json"])).unwrap();
        assert_eq!(parsed.value("format"), "json");

        assert!(!parse_format("text").unwrap());
        assert!(parse_format("json").unwrap());
        assert_eq!(
            parse_format("yaml").unwrap_err(),
            "alias.check takes text or json for format, got \"yaml\""
        );
        assert_eq!(
            parse_format("-h").unwrap_err(),
            "alias.check takes text or json for format, got \"-h\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        let error = crate::object::params::parse("cli.alias.check", PARAMS, &args(&["json", "x"]))
            .err()
            .unwrap();
        assert_eq!(
            error,
            "cli.alias.check takes at most 1 argument (format), got extra \"x\""
        );
    }

    #[test]
    fn text_and_json_modes_succeed_on_a_clean_layout() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));

        assert!(matches!(call(&[], &layout), Ok(Outcome::Done)));
        assert!(matches!(call(&["json"], &layout), Ok(Outcome::Done)));
        assert!(matches!(call(&["format=json"], &layout), Ok(Outcome::Done)));
    }
}
