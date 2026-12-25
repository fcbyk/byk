//! `cli.completion` 对象的函数：转发到现有补全实现，旧 `-c completion` 行为不变。

use super::params::{Param, Parsed};
use super::{COMPLETION, help};
use crate::builtin::completion as imp;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const CANDIDATES_PARAMS: &[Param] = &[Param::rest("args", "string[]")];
pub(super) const SCRIPT_PARAMS: &[Param] =
    &[Param::required("shell", "zsh | bash | fish | powershell | pwsh")];

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(help::render(&COMPLETION).as_bytes())?;
    Ok(Outcome::Done)
}

pub(super) fn status(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    let text = imp::status_text()?;
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

pub(super) fn install(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    imp::install_current()?;
    Ok(Outcome::Done)
}

pub(super) fn uninstall(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    imp::uninstall_current()?;
    Ok(Outcome::Done)
}

/// 剩余参数原样转发给现有协议实现，由它自己解释选项。
pub(super) fn candidates(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    imp::candidates(parsed.rest(), layout)?;
    Ok(Outcome::Done)
}

pub(super) fn script(parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    crate::completion::generate(parsed.value("shell"))?;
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
            std::env::temp_dir().join("byk-object-completion-test"),
            std::env::temp_dir().join("byk-object-completion-alias"),
        )
    }

    #[test]
    fn zero_argument_functions_refuse_arguments() {
        for path in [
            "cli.completion.help",
            "cli.completion.status",
            "cli.completion.install",
            "cli.completion.uninstall",
        ] {
            let error = crate::object::params::parse(path, &[], &args(&["extra"]))
                .err()
                .unwrap();
            assert_eq!(error, format!("{path} takes no arguments, got \"extra\""));
        }
    }

    #[test]
    fn script_needs_exactly_one_shell() {
        let error = crate::object::params::parse("cli.completion.script", SCRIPT_PARAMS, &[])
            .err()
            .unwrap();
        assert_eq!(
            error,
            "cli.completion.script is missing required parameters: shell"
        );

        let error = crate::object::params::parse(
            "cli.completion.script",
            SCRIPT_PARAMS,
            &args(&["zsh", "bash"]),
        )
        .err()
        .unwrap();
        assert_eq!(
            error,
            "cli.completion.script takes at most 1 argument (shell), got extra \"bash\""
        );
    }

    #[test]
    fn script_rejects_unknown_shells_like_the_generator() {
        let parsed = crate::object::params::parse(
            "cli.completion.script",
            SCRIPT_PARAMS,
            &args(&["nope"]),
        )
        .unwrap();
        let error = script(&parsed, &layout()).err().unwrap();
        assert!(error.contains("Unsupported shell: nope"), "{error}");
    }

    #[test]
    fn script_accepts_a_named_shell() {
        let parsed = crate::object::params::parse(
            "cli.completion.script",
            SCRIPT_PARAMS,
            &args(&["shell=bash"]),
        )
        .unwrap();
        assert_eq!(parsed.value("shell"), "bash");
    }

    #[test]
    fn candidates_take_rest_arguments_verbatim() {
        let parsed = crate::object::params::parse(
            "cli.completion.candidates",
            CANDIDATES_PARAMS,
            &args(&["--with-descriptions", "key=value", "-h"]),
        )
        .unwrap();
        assert_eq!(
            parsed.rest(),
            &args(&["--with-descriptions", "key=value", "-h"])
        );
    }
}
