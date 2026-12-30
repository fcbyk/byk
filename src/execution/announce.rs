//! 别名执行提示块：ID、工作目录与解析后的命令。
//!
//! 默认两行（`> ID cwd` / `> 命令`）；第一行超过显示宽度上限时把 cwd 移到
//! 缩进续行，避免长路径在第一行里挤成一团。

use std::path::Path;

use colored::Colorize;

use crate::model::ResolvedAlias;
use crate::utils::display::get_display_width;
use crate::utils::path::display_path;

/// 第一行（`> ` + ID + 空格 + cwd）的最大显示宽度；超过就把 cwd 移到下一行。
const MAX_HEADER_WIDTH: usize = 100;

/// 别名身份：`(别名文件路径).key`；根别名不带尾点。
///
/// 路径用展示形态（家目录缩成 `~`）。提示行与调用链共用这个标识，不再依赖域。
pub(super) fn alias_id(resolved: &ResolvedAlias, key: &str) -> String {
    let base = match &resolved.source_path {
        Some(path) => format!("({})", display_path(path)),
        None => resolved.source.clone(),
    };
    if key.is_empty() {
        base
    } else {
        format!("{}.{}", base, key)
    }
}

fn header_fits_inline(id: &str, cwd: &str) -> bool {
    get_display_width(&format!("> {id} {cwd}")) <= MAX_HEADER_WIDTH
}

/// 打印块头：前导空行 + 身份行（放不下时 cwd 单独缩进两格换行）。
pub(super) fn header(id: &str, cwd: &Path) {
    let cwd = cwd.display().to_string();
    if header_fits_inline(id, &cwd) {
        eprintln!("\n{} {} {}", ">".cyan().bold(), id, cwd.dimmed());
    } else {
        eprintln!("\n{} {}", ">".cyan().bold(), id);
        eprintln!("  {}", cwd.dimmed());
    }
}

fn command_line(command: &str) -> String {
    format!("{} {}", ">".cyan().bold(), command.bold())
}

/// 打印解析后的真实命令；末尾空行与下方输出隔开。
pub(super) fn command(command: &str) {
    eprintln!("{}\n", command_line(command));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AliasValue, to_alias_definition};
    use std::path::PathBuf;

    fn resolved(source_path: Option<&str>, source: &str) -> ResolvedAlias {
        ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Str("echo hi".into())),
            source: source.into(),
            source_path: source_path.map(PathBuf::from),
            paths: Vec::new(),
        }
    }

    #[test]
    fn alias_id_uses_file_path_and_key() {
        let resolved = resolved(Some("/opt/byk/ops.byk.json"), "alias@ops");
        assert_eq!(
            alias_id(&resolved, "dev.build"),
            "(/opt/byk/ops.byk.json).dev.build"
        );
        assert_eq!(alias_id(&resolved, ""), "(/opt/byk/ops.byk.json)");
    }

    #[test]
    fn alias_id_falls_back_to_source_when_path_is_missing() {
        let resolved = resolved(None, "alias@ops");
        assert_eq!(alias_id(&resolved, "dev.build"), "alias@ops.dev.build");
        assert_eq!(alias_id(&resolved, ""), "alias@ops");
    }

    #[test]
    fn header_splits_only_when_wider_than_limit() {
        // `> x ` 占 4 列；总宽正好 100 仍单行，101 才拆
        let at_limit = "a".repeat(MAX_HEADER_WIDTH - 4);
        assert!(header_fits_inline("x", &at_limit));
        let over_limit = "a".repeat(MAX_HEADER_WIDTH - 3);
        assert!(!header_fits_inline("x", &over_limit));
    }

    #[test]
    fn header_width_counts_display_columns_for_cjk() {
        // 48 个全角字 = 96 列，加上 `> x ` 的 4 列正好 100
        assert!(header_fits_inline("x", &"中".repeat(48)));
        assert!(!header_fits_inline("x", &"中".repeat(49)));
    }

    #[test]
    fn command_line_marks_the_command() {
        assert_eq!(strip_ansi(&command_line("echo hi")), "> echo hi");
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
