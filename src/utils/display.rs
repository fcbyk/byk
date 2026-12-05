//! 终端显示工具函数。
//!
//! 提供 CJK 兼容的显示宽度计算、对齐、换行等通用渲染能力。

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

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

/// 按显示宽度折行，词内也能断。
///
/// [`wrap_text`] 保持单词完整，路径这种没有空白的整词就会超宽；这里在放不下时按
/// [`BREAKS`] 里的字符断开（路径断在 `/` 上比断在字母中间好读），实在没有断开点才
/// 从字符中间切。空格仍优先，所以一句正常的话仍然按词折。
pub fn wrap_to_width(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![text.to_string()];
    }

    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        if !current.is_empty() {
            if get_display_width(&current) + 1 + get_display_width(word) <= max_width {
                current.push(' ');
                current.push_str(word);
                continue;
            }
            lines.push(std::mem::take(&mut current));
        }
        current = fit_word(&mut lines, word, max_width);
    }

    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// 断词时可以落的字符：路径按目录断，连字符词按音节断。
const BREAKS: [char; 3] = ['/', '-', '_'];

/// 把放不下的词切开，溢出的段推给 `lines`，剩下的留给调用方接后续的词。
fn fit_word(lines: &mut Vec<String>, word: &str, max_width: usize) -> String {
    let mut rest = word;

    while get_display_width(rest) > max_width {
        let cut = break_index(rest, max_width);
        lines.push(rest[..cut].to_string());
        rest = &rest[cut..];
    }

    rest.to_string()
}

/// `max_width` 以内最靠后的断开点（字节偏移）。没有断开点就按字符边界切；
/// 一个字符都放不下时也至少前进一个字符，否则外层循环会原地打转。
fn break_index(text: &str, max_width: usize) -> usize {
    let mut width = 0;
    let mut last_fit = 0;
    let mut last_break = 0;

    for (index, ch) in text.char_indices() {
        let ch_width = ch.width().unwrap_or(0);
        if width + ch_width > max_width {
            break;
        }
        width += ch_width;
        last_fit = index + ch.len_utf8();
        if BREAKS.contains(&ch) {
            last_break = last_fit;
        }
    }

    let first = text.chars().next().map_or(0, char::len_utf8);
    let cut = if last_break > 0 { last_break } else { last_fit };
    cut.max(first)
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
    fn wrap_to_width_keeps_a_fitting_line() {
        assert_eq!(wrap_to_width("hello world", 20), vec!["hello world"]);
    }

    #[test]
    fn wrap_to_width_prefers_spaces() {
        assert_eq!(wrap_to_width("hello world", 7), vec!["hello", "world"]);
    }

    #[test]
    fn wrap_to_width_splits_a_word_without_spaces() {
        assert_eq!(
            wrap_to_width("/home/u/projects", 8),
            vec!["/home/u/", "projects"]
        );
    }

    #[test]
    fn wrap_to_width_breaks_paths_at_separators() {
        // 断在放得下的最后一个 `/` 之后，续行不以裸露的单字母开头
        assert_eq!(
            wrap_to_width("~/long/path/inside/a/deeply/nested", 20),
            vec!["~/long/path/inside/", "a/deeply/nested"]
        );
    }

    #[test]
    fn wrap_to_width_breaks_hyphenated_words_at_the_hyphen() {
        assert_eq!(
            wrap_to_width("well-known-thing", 11),
            vec!["well-known-", "thing"]
        );
    }

    #[test]
    fn wrap_to_width_prefers_the_separator_over_the_character_boundary() {
        assert_eq!(wrap_to_width("aaa/bbbbbb", 6), vec!["aaa/", "bbbbbb"]);
    }

    #[test]
    fn wrap_to_width_advances_without_any_break_point() {
        assert_eq!(wrap_to_width("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
    }

    #[test]
    fn wrap_to_width_counts_cjk_double() {
        assert_eq!(wrap_to_width("你好世界", 4), vec!["你好", "世界"]);
    }

    #[test]
    fn wrap_to_width_returns_one_empty_line_for_empty_text() {
        assert_eq!(wrap_to_width("", 10), vec![""]);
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
}
