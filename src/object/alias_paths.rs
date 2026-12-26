//! `cli.alias.paths`：打印扫描到的别名文件路径，可限定一个域。

use super::params::{Param, Parsed};
use crate::builtin::paths as imp;
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

pub(super) const PARAMS: &[Param] = &[
    Param::optional("domain", "string"),
    Param::with_default("format", "text | json", "text"),
];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let json = parse_format(parsed.value("format"))?;
    imp::report_alias_files(json, parsed.get("domain"), layout)?;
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
    fn params_default_to_all_domains_and_text() {
        let parsed =
            crate::object::params::parse("cli.alias.paths", PARAMS, &args(&[])).unwrap();
        assert_eq!(parsed.get("domain"), None);
        assert_eq!(parsed.value("format"), "text");

        let parsed = crate::object::params::parse(
            "cli.alias.paths",
            PARAMS,
            &args(&["work", "json"]),
        )
        .unwrap();
        assert_eq!(parsed.get("domain"), Some("work"));
        assert_eq!(parsed.value("format"), "json");

        let parsed = crate::object::params::parse(
            "cli.alias.paths",
            PARAMS,
            &args(&["domain=work", "format=json"]),
        )
        .unwrap();
        assert_eq!(parsed.get("domain"), Some("work"));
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
            &crate::object::params::parse(
                "cli.alias.paths",
                PARAMS,
                &args(&["format=yaml"]),
            )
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
    fn unknown_domain_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let error = run(
            &crate::object::params::parse("cli.alias.paths", PARAMS, &args(&["nope"])).unwrap(),
            &layout(&temp),
        )
        .err()
        .unwrap();
        assert!(error.contains("unknown domain \"nope\""), "{error}");
        assert!(error.contains("work"), "{error}");
    }
}
