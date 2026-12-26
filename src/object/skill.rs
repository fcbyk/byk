//! `cli.skill` 对象的函数：只做寻址后的参数校验与转发，旧 `-c skill` 行为不变。

use super::{SKILL, help};
use crate::builtin::skill as imp;
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) fn help(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("help", args)?;
    write_stdout(help::render(&SKILL).as_bytes())?;
    Ok(Outcome::Done)
}

pub(super) fn print(args: &[String], _layout: &PathLayout) -> CommandResult {
    no_args("print", args)?;
    write_stdout(imp::skill_text().as_bytes())?;
    Ok(Outcome::Done)
}

/// `path [force]`：force 接受 `true` / `false` 或数字（0 为 false，非零为 true）。
pub(super) fn install(args: &[String], _layout: &PathLayout) -> CommandResult {
    let (path, force) = parse_install(args)?;
    imp::install_into(path, force, imp::ForceHint::Boolean)?;
    Ok(Outcome::Done)
}

fn parse_install(args: &[String]) -> Result<(&str, bool), String> {
    let Some((path, rest)) = args.split_first() else {
        return Err(trf!(
            "skill.install requires one argument: path (directory to install into)\nHint: pass a directory such as ~/.claude/skills",
            "skill.install 需要一个参数：path（要安装到的目录）\n提示：传一个目录，如 ~/.claude/skills"
        ));
    };
    if let Some(extra) = rest.get(1) {
        return Err(trf!(
            "skill.install takes at most two arguments (path, force), got extra {:?}",
            "skill.install 最多接受两个参数（path、force），多出 {:?}",
            extra
        ));
    }
    let force = match rest.first().map(String::as_str) {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => match other.parse::<i64>() {
            Ok(0) => false,
            Ok(_) => true,
            Err(_) => {
                return Err(trf!(
                    "skill.install takes true, false, or a number for force, got {:?}",
                    "skill.install 的 force 只接受 true、false 或数字，得到 {:?}",
                    other
                ));
            }
        },
    };
    Ok((path, force))
}

fn no_args(name: &str, args: &[String]) -> Result<(), String> {
    match args.first() {
        Some(extra) => Err(trf!(
            "`skill.{}` takes no arguments, got {:?}",
            "`skill.{}` 不接受参数，多出 {:?}",
            name,
            extra
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-skill-test"),
            std::env::temp_dir().join("byk-object-skill-alias"),
        )
    }

    #[test]
    fn zero_argument_functions_refuse_arguments() {
        for (name, run) in [
            ("help", help as fn(&[String], &PathLayout) -> CommandResult),
            ("print", print),
        ] {
            let error = run(&args(&["extra"]), &layout()).err().unwrap();
            assert_eq!(
                error,
                format!("`skill.{name}` takes no arguments, got \"extra\"")
            );
        }
    }

    #[test]
    fn install_requires_a_path() {
        let error = install(&[], &layout()).err().unwrap();
        assert!(
            error.starts_with("skill.install requires one argument: path (directory to install into)"),
            "{error}"
        );
        assert!(error.contains("~/.claude/skills"), "{error}");
    }

    #[test]
    fn install_rejects_extra_arguments() {
        let error = install(&args(&["skills", "true", "more"]), &layout())
            .err()
            .unwrap();
        assert_eq!(
            error,
            "skill.install takes at most two arguments (path, force), got extra \"more\""
        );
    }

    #[test]
    fn install_rejects_values_that_are_not_boolean_or_number() {
        for value in ["yes", "--force", "TRUE", "1.5"] {
            let error = install(&args(&["skills", value]), &layout())
                .err()
                .unwrap();
            assert_eq!(
                error,
                format!("skill.install takes true, false, or a number for force, got {value:?}")
            );
        }
    }

    #[test]
    fn numeric_force_converts_zero_to_false_and_others_to_true() {
        for (value, expected) in [("0", false), ("1", true), ("-2", true)] {
            assert_eq!(
                parse_install(&args(&["skills", value])).unwrap(),
                ("skills", expected),
                "{value}"
            );
        }
        assert_eq!(parse_install(&args(&["skills"])).unwrap(), ("skills", false));
        assert_eq!(
            parse_install(&args(&["skills", "false"])).unwrap(),
            ("skills", false)
        );
        assert_eq!(
            parse_install(&args(&["skills", "true"])).unwrap(),
            ("skills", true)
        );
    }

    #[test]
    fn install_writes_the_skill_into_the_given_directory() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let raw = root.to_string_lossy().into_owned();

        install(&args(&[&raw]), &layout()).unwrap();

        assert_eq!(
            fs::read_to_string(root.join("byk-use").join("SKILL.md")).unwrap(),
            imp::skill_text()
        );
    }

    #[test]
    fn omitted_and_false_force_behave_the_same() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let dir = root.join("byk-use");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "mine\n").unwrap();
        let raw = root.to_string_lossy().into_owned();

        for args in [
            vec![raw.as_str()],
            vec![raw.as_str(), "false"],
            vec![raw.as_str(), "0"],
        ] {
            let error = install(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &layout())
                .err()
                .unwrap();
            assert!(error.contains("not generated by byk"), "{error}");
            assert!(
                error.contains("pass true for force to overwrite it"),
                "{error}"
            );
        }
        assert_eq!(fs::read_to_string(dir.join("SKILL.md")).unwrap(), "mine\n");
    }

    #[test]
    fn true_force_overwrites_a_foreign_file() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let dir = root.join("byk-use");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "mine\n").unwrap();
        let raw = root.to_string_lossy().into_owned();

        install(&args(&[&raw, "true"]), &layout()).unwrap();

        assert_eq!(
            fs::read_to_string(dir.join("SKILL.md")).unwrap(),
            imp::skill_text()
        );
    }

    #[test]
    fn print_accepts_no_arguments_and_succeeds() {
        // 正文由 skill_text 生成，内容本身在 builtin::skill 的测试里覆盖。
        assert!(print(&[], &layout()).is_ok());
    }

    #[test]
    fn skill_help_lists_the_three_functions() {
        let text = help::render(&SKILL);
        let stripped = strip_ansi(&text);

        assert!(stripped.contains("skill.help()"), "{stripped}");
        assert!(
            stripped.contains("skill.install(path: string, force: boolean = false)"),
            "{stripped}"
        );
        assert!(stripped.contains("skill.print()"), "{stripped}");
        assert!(
            stripped.contains("# path: target directory, e.g. ~/.claude/skills"),
            "{stripped}"
        );
        assert!(
            stripped.contains(
                "# force: overwrite files not generated by byk or follow symlinks"
            ),
            "{stripped}"
        );
    }

    fn strip_ansi(text: &str) -> String {
        let mut output = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                output.push(c);
            }
        }
        output
    }
}
