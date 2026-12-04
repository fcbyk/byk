//! 终端显示工具函数。
//!
//! 提供 CJK 兼容的显示宽度计算、对齐、换行等通用渲染能力。

use unicode_width::UnicodeWidthStr;

/// 获取字符串的终端显示宽度（CJK 兼容）。
pub fn get_display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// 获取终端宽度，无法获取时返回 80。
pub fn get_terminal_width() -> u16 {
    use terminal_size::{Width, terminal_size};
    if let Some((Width(w), _)) = terminal_size() {
        w
    } else {
        80
    }
}

/// 将文本按指定显示宽度换行，保持单词完整性。
pub fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![text.to_string()];
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for word in &words {
        if current.is_empty() {
            current = word.to_string();
        } else {
            let candidate = format!("{} {}", current, word);
            if get_display_width(&candidate) <= max_width {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            }
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }

    if lines.is_empty() {
        lines.push(String::new());
    }

    lines
}

/// 两列的缩进与列间距。
const COLUMN_INDENT: usize = 2;
const COLUMN_GAP: usize = 2;
/// 折行后描述多缩进两格：与标签左对齐后再让一格，视觉上从属于上一行。
const STACKED_INDENT: usize = 4;

/// 两列对齐：标签加粗着色，描述变暗跟在两个空格之后。
///
/// 一行放不下时整块改为「标签一行、描述缩进四格另起一行」——把折行权抓在
/// 自己手里，否则终端会在任意字符处硬切，读起来断成两截。描述仍超出时按
/// [`wrap_text`] 继续折。
pub fn two_column_lines(rows: &[(String, String)], width: usize) -> Vec<String> {
    use colored::Colorize;

    let Some(label_width) = rows.iter().map(|(label, _)| get_display_width(label)).max() else {
        return Vec::new();
    };

    let inline = rows.iter().all(|(_, desc)| {
        COLUMN_INDENT + label_width + COLUMN_GAP + get_display_width(desc) <= width
    });

    let mut lines = Vec::new();
    for (label, desc) in rows {
        if inline {
            let pad = " ".repeat(label_width - get_display_width(label));
            lines.push(format!(
                "{}{}{}{}{}",
                " ".repeat(COLUMN_INDENT),
                label.cyan().bold(),
                pad,
                " ".repeat(COLUMN_GAP),
                desc.dimmed()
            ));
            continue;
        }

        lines.push(format!(
            "{}{}",
            " ".repeat(COLUMN_INDENT),
            label.cyan().bold()
        ));
        let budget = width.saturating_sub(STACKED_INDENT).max(1);
        for part in wrap_text(desc, budget) {
            lines.push(format!("{}{}", " ".repeat(STACKED_INDENT), part.dimmed()));
        }
    }
    lines
}

/// 将控制字符转为转义表示，避免破坏终端渲染。
///
/// 执行时用原始字符串，仅显示时调用此函数。
pub fn escape_for_display(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_width_ascii() {
        assert_eq!(get_display_width("hello"), 5);
        assert_eq!(get_display_width("a b c"), 5);
    }

    #[test]
    fn display_width_empty() {
        assert_eq!(get_display_width(""), 0);
    }

    #[test]
    fn display_width_cjk() {
        // 每个中文字符宽度为 2
        assert_eq!(get_display_width("你好"), 4);
        assert_eq!(get_display_width("中文测试"), 8);
    }

    #[test]
    fn display_width_mixed() {
        // "hello你好" = 5 + 4 = 9
        assert_eq!(get_display_width("hello你好"), 9);
    }

    #[test]
    fn display_width_emoji() {
        // emoji 宽度通常为 2
        assert_eq!(get_display_width("🚀"), 2);
    }

    #[test]
    fn terminal_width_is_positive() {
        // 无论是否检测到终端，返回值都应该 > 0
        assert!(get_terminal_width() > 0);
    }

    #[test]
    fn wrap_zero_max_width_returns_original() {
        assert_eq!(wrap_text("hello world", 0), vec!["hello world"]);
    }

    #[test]
    fn wrap_empty_text_returns_empty_vec() {
        assert_eq!(wrap_text("", 10), Vec::<String>::new());
    }

    #[test]
    fn wrap_whitespace_only() {
        assert_eq!(wrap_text("   ", 10), Vec::<String>::new());
    }

    #[test]
    fn wrap_single_word_under_width() {
        assert_eq!(wrap_text("hello", 10), vec!["hello"]);
    }

    #[test]
    fn wrap_single_word_equals_width() {
        assert_eq!(wrap_text("hello", 5), vec!["hello"]);
    }

    #[test]
    fn wrap_single_word_longer_than_width() {
        assert_eq!(wrap_text("hello world", 4), vec!["hello", "world"]);
    }

    #[test]
    fn wrap_fits_in_one_line() {
        assert_eq!(wrap_text("hello world rust", 20), vec!["hello world rust"]);
    }

    #[test]
    fn wrap_splits_across_lines() {
        // "hello world rust": hello(5) + 空格 + world(5) = 11, 再加 rust(4) 超出 10
        assert_eq!(
            wrap_text("hello world rust", 10),
            vec!["hello", "world rust"]
        );
    }

    #[test]
    fn wrap_exact_boundary() {
        // "abc def" 宽度 7，宽度 7 刚好
        assert_eq!(wrap_text("abc def", 7), vec!["abc def"]);
        // "abc de" 宽度 6，但 "abc def" 宽度 7 超出 6
        assert_eq!(wrap_text("abc def", 6), vec!["abc", "def"]);
    }

    #[test]
    fn wrap_multiple_lines() {
        assert_eq!(
            wrap_text("a b c d e f g h i j", 5),
            vec!["a b c", "d e f", "g h i", "j"]
        );
    }

    #[test]
    fn wrap_cjk_words() {
        // 纯中文没有空白，会被当成一个整体，不切分
        let result = wrap_text("你好世界", 2);
        assert_eq!(result, vec!["你好世界"]);
    }

    #[test]
    fn escape_no_special_chars() {
        assert_eq!(escape_for_display("hello world"), "hello world");
    }

    #[test]
    fn escape_empty() {
        assert_eq!(escape_for_display(""), "");
    }

    #[test]
    fn escape_newline() {
        assert_eq!(escape_for_display("a\nb"), "a\\nb");
    }

    #[test]
    fn escape_carriage_return() {
        assert_eq!(escape_for_display("a\rb"), "a\\rb");
    }

    #[test]
    fn escape_tab() {
        assert_eq!(escape_for_display("a\tb"), "a\\tb");
    }

    #[test]
    fn escape_backslash() {
        // 反斜杠先转义，结果正确
        assert_eq!(escape_for_display("a\\b"), "a\\\\b");
    }

    #[test]
    fn escape_multiple() {
        assert_eq!(escape_for_display("a\nb\tc\rd\\e"), "a\\nb\\tc\\rd\\\\e");
    }

    #[test]
    fn escape_double_backslash_already_escaped_like() {
        assert_eq!(escape_for_display("\\\\"), "\\\\\\\\");
    }

    /// 去除 ANSI 转义码，方便断言。
    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c != '\x1b' {
                result.push(c);
                continue;
            }
            for inner in chars.by_ref() {
                if inner.is_alphabetic() {
                    break;
                }
            }
        }
        result
    }

    fn row(label: &str, desc: &str) -> (String, String) {
        (label.to_string(), desc.to_string())
    }

    #[test]
    fn two_column_empty() {
        assert!(two_column_lines(&[], 80).is_empty());
    }

    #[test]
    fn two_column_aligns_descriptions() {
        let lines = two_column_lines(&[row("a", "First"), row("long-name", "Second")], 80);
        let plain: Vec<String> = lines.iter().map(|line| strip_ansi(line)).collect();
        assert_eq!(plain, vec!["  a          First", "  long-name  Second"]);
    }

    #[test]
    fn two_column_single_row_has_no_padding() {
        let lines = two_column_lines(&[row("byk", "Run")], 80);
        assert_eq!(strip_ansi(&lines[0]), "  byk  Run");
    }

    #[test]
    fn two_column_stacks_when_the_row_does_not_fit() {
        let rows = [
            row(
                "byk <alias>... [args]",
                "Run an alias from the merged space",
            ),
            row("byk - <command> [args]", "Run a built-in command"),
        ];
        let plain: Vec<String> = two_column_lines(&rows, 50)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(
            plain,
            vec![
                "  byk <alias>... [args]",
                "    Run an alias from the merged space",
                "  byk - <command> [args]",
                "    Run a built-in command",
            ]
        );
    }

    #[test]
    fn two_column_wraps_a_description_that_still_overflows() {
        let rows = [row("cmd", "Run an alias from the merged space")];
        let plain: Vec<String> = two_column_lines(&rows, 30)
            .iter()
            .map(|line| strip_ansi(line))
            .collect();
        assert_eq!(
            plain,
            vec!["  cmd", "    Run an alias from the", "    merged space",]
        );
    }
}
