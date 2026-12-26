//! `cli.check`：检查别名文件的问题，参数校验后转发到内置 check 实现。

use crate::builtin::check as imp;
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

/// `format?`：`text`（默认）输出文本报告，`json` 输出 JSON 报告；退出码透传 check。
pub(super) fn run(args: &[String], layout: &PathLayout) -> CommandResult {
    let json = parse_format(args)?;
    let code = imp::report(json, layout)?;
    Ok(Outcome::from_code(code))
}

fn parse_format(args: &[String]) -> Result<bool, String> {
    let Some((format, rest)) = args.split_first() else {
        return Ok(false);
    };
    if let Some(extra) = rest.first() {
        return Err(trf!(
            "check takes at most one argument (format), got extra {:?}",
            "check 最多接受一个参数（format），多出 {:?}",
            extra
        ));
    }
    match format.as_str() {
        "text" => Ok(false),
        "json" => Ok(true),
        other => Err(trf!(
            "check takes text or json for format, got {:?}",
            "check 的 format 只接受 text 或 json，得到 {:?}",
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
            std::env::temp_dir().join("byk-object-check-test"),
            std::env::temp_dir().join("byk-object-check-alias"),
        )
    }

    #[test]
    fn format_defaults_to_text_and_accepts_only_text_or_json() {
        assert!(!parse_format(&[]).unwrap());
        assert!(!parse_format(&args(&["text"])).unwrap());
        assert!(parse_format(&args(&["json"])).unwrap());
        assert_eq!(
            parse_format(&args(&["yaml"])).unwrap_err(),
            "check takes text or json for format, got \"yaml\""
        );
        assert_eq!(
            parse_format(&args(&["-h"])).unwrap_err(),
            "check takes text or json for format, got \"-h\""
        );
    }

    #[test]
    fn extra_arguments_are_rejected() {
        assert_eq!(
            parse_format(&args(&["json", "x"])).unwrap_err(),
            "check takes at most one argument (format), got extra \"x\""
        );
    }

    #[test]
    fn text_and_json_modes_succeed_on_a_clean_layout() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));

        assert!(matches!(run(&[], &layout), Ok(Outcome::Done)));
        assert!(matches!(run(&args(&["json"]), &layout), Ok(Outcome::Done)));
    }
}
