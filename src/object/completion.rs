//! `cli.completion` 对象的函数：转发到现有补全实现，旧 `-c completion` 行为不变。

use super::{COMPLETION, help};
use crate::builtin::completion as imp;
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) fn help(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("help", args)?;
    write_stdout(help::render(&COMPLETION).as_bytes())?;
    Ok(Outcome::Done)
}

pub(super) fn status(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("status", args)?;
    let text = imp::status_text()?;
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

pub(super) fn install(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("install", args)?;
    imp::install_current()?;
    Ok(Outcome::Done)
}

pub(super) fn uninstall(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("uninstall", args)?;
    imp::uninstall_current()?;
    Ok(Outcome::Done)
}

/// 命令行函数：参数原样转发给现有协议实现，由它自己解释选项。
pub(super) fn candidates(args: &[String], layout: &PathLayout) -> CommandResult {
    imp::candidates(args, layout)?;
    Ok(Outcome::Done)
}

pub(super) fn script(args: &[String], _layout: &PathLayout) -> CommandResult {
    let Some((shell, rest)) = args.split_first() else {
        return Err(trf!(
            "completion.script requires one argument: shell (zsh, bash, fish, powershell, pwsh)",
            "completion.script 需要一个参数：shell（zsh、bash、fish、powershell、pwsh）"
        ));
    };
    if let Some(extra) = rest.first() {
        return Err(trf!(
            "completion.script takes one argument (shell), got extra {:?}",
            "completion.script 只接受一个参数（shell），多出 {:?}",
            extra
        ));
    }
    crate::completion::generate(shell)?;
    Ok(Outcome::Done)
}

fn no_args(name: &str, args: &[String]) -> Result<(), String> {
    match args.first() {
        Some(extra) => Err(trf!(
            "`completion.{}` takes no arguments, got {:?}",
            "`completion.{}` 不接受参数，多出 {:?}",
            name,
            extra
        )),
        None => Ok(()),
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
            std::env::temp_dir().join("byk-object-completion-test"),
            std::env::temp_dir().join("byk-object-completion-alias"),
        )
    }

    #[test]
    fn zero_argument_functions_refuse_arguments() {
        for (name, run) in [
            ("help", help as fn(&[String], &PathLayout) -> CommandResult),
            ("status", status),
            ("install", install),
            ("uninstall", uninstall),
        ] {
            let error = run(&args(&["extra"]), &layout()).err().unwrap();
            assert_eq!(
                error,
                format!("`completion.{name}` takes no arguments, got \"extra\"")
            );
        }
    }

    #[test]
    fn script_needs_exactly_one_shell() {
        let error = script(&[], &layout()).err().unwrap();
        assert!(error.contains("requires one argument: shell"), "{error}");
        assert!(error.contains("pwsh"), "{error}");

        let error = script(&args(&["zsh", "bash"]), &layout()).err().unwrap();
        assert!(error.contains("takes one argument (shell)"), "{error}");
        assert!(error.contains("got extra \"bash\""), "{error}");
    }

    #[test]
    fn script_rejects_unknown_shells_like_the_generator() {
        let error = script(&args(&["nope"]), &layout()).err().unwrap();
        assert!(error.contains("Unsupported shell: nope"), "{error}");
    }
}
