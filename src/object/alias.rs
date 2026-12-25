//! `cli.alias`：别名相关操作对象（检查别名文件、解析别名、文件域）。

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
        assert!(
            text.contains("alias.check(format: text | json = text)"),
            "{text}"
        );
        assert!(text.contains("alias.resolve(...args: string[])"), "{text}");
        assert!(
            text.contains("alias.legacyResolve(...args: string[])"),
            "{text}"
        );
        assert!(text.contains("alias.list(limit?: number)"), "{text}");
        assert!(
            text.contains("alias.paths(domain?: string, format: text | json = text)"),
            "{text}"
        );
        assert!(text.contains("alias.file(...args: string[])"), "{text}");
        assert!(
            text.contains("alias.run(scope: string, ...args: string[])"),
            "{text}"
        );
        assert!(text.contains("alias.domain"), "{text}");
        assert!(
            text.contains("# Key form: DOMAIN@NAME.alias.path; prints the resolution result when it matches"),
            "{text}"
        );
    }

    #[test]
    fn alias_help_rejects_arguments() {
        let error = crate::object::params::parse(
            "cli.alias.help",
            &[],
            &["extra".to_string()],
        )
        .err()
        .unwrap();
        assert_eq!(error, "cli.alias.help takes no arguments, got \"extra\"");
    }
}
