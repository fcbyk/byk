//! `cli.alias.paths`：列出指定目录中的别名文件路径。

use super::params::{Param, Parsed};
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::output::paths as imp;

pub(super) const PARAMS: &[Param] = &[
    Param::optional("path", "string"),
    Param::with_default("format", "text | json", "text"),
];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let json = parse_format(parsed.value("format"))?;
    imp::report_alias_files(json, parsed.get("path"), layout)?;
    Ok(Outcome::Done)
}

fn parse_format(format: &str) -> Result<bool, String> {
    match format {
        "text" => Ok(false),
        "json" => Ok(true),
        other => Err(trf!(
            "alias.paths takes text or json for format, got {:?}",
            "alias.paths 的 format 只接受 text 或 json，得到 {:?}",
            other
        )),
    }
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

    #[test]
    fn params_default_path_to_none_and_format_to_text() {
        let parsed = crate::object::params::parse("cli.alias.paths", PARAMS, &args(&[])).unwrap();
        assert_eq!(parsed.get("path"), None);
        assert_eq!(parsed.value("format"), "text");

        let parsed =
            crate::object::params::parse("cli.alias.paths", PARAMS, &args(&["/tmp", "json"]))
                .unwrap();
        assert_eq!(parsed.get("path"), Some("/tmp"));
        assert_eq!(parsed.value("format"), "json");

        let parsed = crate::object::params::parse(
            "cli.alias.paths",
            PARAMS,
            &args(&["path=/tmp", "format=json"]),
        )
        .unwrap();
        assert_eq!(parsed.get("path"), Some("/tmp"));
        assert_eq!(parsed.value("format"), "json");
    }

    #[test]
    fn format_accepts_only_text_or_json() {
        assert!(!parse_format("text").unwrap());
        assert!(parse_format("json").unwrap());
        assert_eq!(
            parse_format("yaml").unwrap_err(),
            "alias.paths takes text or json for format, got \"yaml\""
        );
    }

    #[test]
    fn invalid_format_fails_before_printing() {
        let temp = tempfile::tempdir().unwrap();
        let error = run(
            &crate::object::params::parse("cli.alias.paths", PARAMS, &args(&["format=yaml"]))
                .unwrap(),
            &layout(&temp),
        )
        .err()
        .unwrap();
        assert_eq!(
            error,
            "alias.paths takes text or json for format, got \"yaml\""
        );
    }

    #[test]
    fn missing_path_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing");
        let error = run(
            &crate::object::params::parse(
                "cli.alias.paths",
                PARAMS,
                &args(&[missing.to_str().unwrap()]),
            )
            .unwrap(),
            &layout(&temp),
        )
        .err()
        .unwrap();
        assert_eq!(error, format!("path not found: {}", missing.display()));
    }
}
