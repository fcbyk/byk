//! 帮助与页面共用的两列表格。
//!
//! `section` 不折行，用于帮助段；`two_column` 按终端宽度折行，用于 `-h` 与
//! `--scope` 的选项、域清单。标题与空态仍由调用方决定。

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
            styled_label(name),
            " ".repeat(width - get_display_width(name)),
            description.as_ref()
        ));
    }
    output
}

/// 渲染帮助里的标签：选项名青色加粗，占位符 `<...>` / `[...]` 青色不加粗，
/// 逗号与空白保持普通颜色。
fn styled_label(label: &str) -> String {
    let mut output = String::new();
    let mut rest = label;
    while !rest.is_empty() {
        let first = rest.chars().next().unwrap();
        if first == '<' || first == '[' {
            let close = if first == '<' { '>' } else { ']' };
            if let Some(end) = rest.find(close) {
                let (placeholder, tail) = rest.split_at(end + close.len_utf8());
                output.push_str(&placeholder.cyan().to_string());
                rest = tail;
                continue;
            }
        }
        if first == ',' || first.is_whitespace() {
            output.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let next = rest
            .find(|c: char| c == ',' || c.is_whitespace() || c == '<' || c == '[')
            .unwrap_or(rest.len());
        if next == 0 {
            // 没有闭合的 `<` / `[`：按普通词处理，逐字符前进避免死循环
            output.push_str(&first.to_string().cyan().bold().to_string());
            rest = &rest[first.len_utf8()..];
        } else {
            let (word, tail) = rest.split_at(next);
            output.push_str(&word.cyan().bold().to_string());
            rest = tail;
        }
    }
    output
}

/// `Usage:` 一行；终端放不下时按词折行，续行对齐到 `Usage:` 之后。
pub(crate) fn usage_lines(text: &str, terminal_width: usize) -> Vec<String> {
    let label = tr!("Usage:", "用法:");
    let indent_width = get_display_width(label) + 1;
    let available = terminal_width
        .saturating_sub(indent_width)
        .max(MIN_TEXT_WIDTH);
    let indent = " ".repeat(indent_width);

    let mut wrapped = crate::utils::display::wrap_to_width(text, available).into_iter();
    let first = wrapped.next().unwrap_or_default();
    let mut lines = vec![format!("{} {}", label.green().bold(), first)];
    lines.extend(wrapped.map(|rest| format!("{indent}{rest}")));
    lines
}

/// 不带 `Usage:` 标签的后续用法行：缩进与首行正文对齐，超宽时同样折行对齐。
pub(crate) fn indented_usage_lines(text: &str, terminal_width: usize) -> Vec<String> {
    let indent_width = get_display_width(tr!("Usage:", "用法:")) + 1;
    let available = terminal_width
        .saturating_sub(indent_width)
        .max(MIN_TEXT_WIDTH);
    let indent = " ".repeat(indent_width);

    crate::utils::display::wrap_to_width(text, available)
        .into_iter()
        .map(|line| format!("{indent}{line}"))
        .collect()
}

/// 两列表：标签按 `label_width` 补齐，描述超宽折到描述列对齐的续行。
///
/// `label_width` 与各行的补齐都按显示宽度算（标签可能含中文占位符，如 `<命令>`）；
/// 描述里可能有一整条路径，单个词也会比剩余宽度长，交给 [`crate::utils::display::wrap_to_width`] 硬折。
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
        let pad = label_width.saturating_sub(get_display_width(label));
        let mut wrapped = crate::utils::display::wrap_to_width(desc, available).into_iter();
        let first = wrapped.next().unwrap_or_default();
        lines.push(format!(
            "  {}{}  {}",
            styled_label(label),
            " ".repeat(pad),
            first
        ));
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

    #[test]
    fn indented_usage_lines_align_with_the_first_usage_body() {
        let label = tr!("Usage:", "用法:");
        let indent_width = get_display_width(label) + 1;
        let lines: Vec<String> = indented_usage_lines("byk -c [COMMAND] [ARGS]...", 80)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();

        assert_eq!(
            lines,
            vec![format!(
                "{}byk -c [COMMAND] [ARGS]...",
                " ".repeat(indent_width)
            )]
        );
    }

    #[test]
    fn two_column_aligns_cjk_labels_by_display_width() {
        let rows = vec![
            ("--scope <TAP | 路径>".to_string(), "甲".to_string()),
            ("-c <命令>".to_string(), "乙".to_string()),
        ];
        let width = rows
            .iter()
            .map(|(label, _)| get_display_width(label))
            .max()
            .unwrap();
        let lines: Vec<String> = two_column(&rows, width, 80)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();

        let head_a = lines[0].split("  甲").next().unwrap();
        let head_b = lines[1].split("  乙").next().unwrap();
        assert_eq!(get_display_width(head_a), get_display_width(head_b));
    }
}
