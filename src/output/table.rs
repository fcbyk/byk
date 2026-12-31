//! 帮助与页面共用的两列表格。
//!
//! `section` 不折行，用于帮助段；`two_column` 按终端宽度折行，用于 `-h` 的
//! 选项表与 `.help` 的命令表。标题与空态仍由调用方决定。

use colored::Colorize;

use crate::i18n::tr;
use crate::utils::display::get_display_width;

/// 描述至少留这么宽：终端窄到放不下标签时宁可溢出，也不逐字折行。
const MIN_TEXT_WIDTH: usize = 20;

/// 两列一组的帮助段；各命令的帮助共用同一份排版。
pub(crate) fn section<S: AsRef<str>>(title: &str, entries: &[(String, S)]) -> String {
    let width = entries
        .iter()
        .map(|(name, _)| get_display_width(name))
        .max()
        .unwrap_or(0);

    let mut output = format!("{}\n", title.green().bold());
    for (name, description) in entries {
        output.push_str(&format!(
            "  {}{}  {}\n",
            name.cyan().bold(),
            " ".repeat(width - get_display_width(name)),
            description.as_ref()
        ));
    }
    output
}

/// `Usage:` 一行；终端放不下时按词折行，续行对齐到 `Usage:` 之后。
/// `text` 里的换行是用法行分隔：首行带 `Usage:` 标签，后续行缩进到同一列。
pub(crate) fn usage_lines(text: &str, terminal_width: usize) -> Vec<String> {
    let label = tr!("Usage:", "用法:");
    let indent_width = get_display_width(label) + 1;
    let available = terminal_width
        .saturating_sub(indent_width)
        .max(MIN_TEXT_WIDTH);
    let indent = " ".repeat(indent_width);

    let mut lines = Vec::new();
    for (index, logical) in text.lines().enumerate() {
        let mut wrapped = crate::utils::display::wrap_to_width(logical, available).into_iter();
        let first = wrapped.next().unwrap_or_default();
        if index == 0 {
            lines.push(format!("{} {}", label.green().bold(), first));
        } else {
            lines.push(format!("{indent}{first}"));
        }
        lines.extend(wrapped.map(|rest| format!("{indent}{rest}")));
    }
    if lines.is_empty() {
        lines.push(format!("{}", label.green().bold()));
    }
    lines
}

/// 两列表：标签按 `label_width` 补齐，描述超宽折到描述列对齐的续行。
///
/// 标签是 `名字@<name>`，域名只允许 ASCII，所以 `len()` 就是显示宽度；描述里可能有一
/// 整条路径，单个词也会比剩余宽度长，交给 [`crate::utils::display::wrap_to_width`] 硬折。
pub(crate) fn two_column(
    rows: &[(String, String)],
    label_width: usize,
    terminal_width: usize,
) -> Vec<String> {
    let column = 2 + label_width + 2;
    let available = terminal_width.saturating_sub(column).max(MIN_TEXT_WIDTH);
    let indent = " ".repeat(column);

    let mut lines = Vec::new();
    for (label, desc) in rows {
        let padded = format!("{:width$}", label, width = label_width);
        let mut wrapped = crate::utils::display::wrap_to_width(desc, available).into_iter();
        let first = wrapped.next().unwrap_or_default();
        lines.push(format!("  {}  {}", padded.cyan().bold(), first));
        for rest in wrapped {
            lines.push(format!("{indent}{rest}"));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for next in chars.by_ref() {
                    if next == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn usage_wraps_to_the_terminal_width_and_keeps_the_indent() {
        let text = "byk [OPTIONS] [ALIAS [SUB_ALIAS]...] [ARGS]...";
        let lines: Vec<String> = usage_lines(text, 30)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();

        assert!(lines.len() > 1);
        for line in &lines {
            assert!(crate::utils::display::get_display_width(line) <= 30);
        }
        assert!(lines[0].starts_with("Usage: "));
        assert!(lines[1].starts_with(&" ".repeat(7)));

        let first = lines[0].strip_prefix("Usage: ").unwrap();
        let mut tokens: Vec<&str> = first.split_whitespace().collect();
        for line in &lines[1..] {
            tokens.extend(line.split_whitespace());
        }
        assert_eq!(tokens, text.split_whitespace().collect::<Vec<_>>());
    }
}
