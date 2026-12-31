//! `cli.alias`：别名相关操作对象（检查别名文件、解析别名、编辑别名文件）。

use super::params::Parsed;
use super::{ALIAS, help};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(help::render(&ALIAS).as_bytes())?;
    Ok(Outcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn alias_help_lists_its_members() {
        let text = strip_ansi(&help::render(&ALIAS));

        assert!(text.contains("alias.help()"), "{text}");
        assert!(text.contains("alias.base(path?: string)"), "{text}");
        assert!(
            text.contains("alias.check(path?: string, format: text | json = text)"),
            "{text}"
        );
        assert!(
            text.contains("alias.resolve(path: string, ...args: string[])"),
            "{text}"
        );
        assert!(text.contains("alias.preview(...args: string[])"), "{text}");
        assert!(text.contains("alias.list(limit?: number)"), "{text}");
        assert!(
            text.contains("alias.paths(path?: string, format: text | json = text)"),
            "{text}"
        );
        assert!(text.contains("alias.file(...args: string[])"), "{text}");
        assert!(
            text.contains("alias.run(path: string, ...args: string[])"),
            "{text}"
        );
        assert!(text.contains("alias.ref\n"), "{text}");
        assert!(
            text.contains("Access alias files in the alias base directory through ref"),
            "{text}"
        );
        assert!(text.contains("ref.<name> runs <name>.byk.json"), "{text}");
        assert!(text.contains("alias.anon(...args: string[])"), "{text}");
        assert!(
            text.contains("Run an alias from the anonymous alias file in the base directory"),
            "{text}"
        );
        assert!(!text.contains("alias.ref("), "{text}");
        assert!(!text.contains("alias.domain"), "{text}");
    }

    #[test]
    fn alias_help_rejects_arguments() {
        let error = crate::object::params::parse("cli.alias.help", &[], &["extra".to_string()])
            .err()
            .unwrap();
        assert_eq!(error, "cli.alias.help takes no arguments, got \"extra\"");
    }
}
