//! `print` 的两页帮助：索引页与逐请求页。
//!
//! 索引只列请求名与一句话；选项和参数写在每个请求自己的帮助页里。

use colored::Colorize;

use crate::i18n::{tr, trf};
use crate::output::table;

use super::requests::{REQUESTS, RequestInfo, options};

pub(super) fn index() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Print what byk knows: where its files are, how an alias resolves, what is broken.\n",
        "打印 byk 知道的信息：文件在哪、别名如何解析、哪里出了问题。\n"
    ));
    output.push_str(tr!(
        "Never runs an alias and never writes to disk.\n\n",
        "从不运行别名，也从不写磁盘。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        tr!(
            "byk -c print <REQUEST> [ARGS]...",
            "byk -c print <请求> [参数]..."
        )
    ));

    let requests: Vec<(String, String)> = REQUESTS
        .iter()
        .map(|info| (info.name.to_string(), info.description.get().to_string()))
        .collect();
    output.push_str(&table::section(tr!("Requests:", "请求:"), &requests));
    output.push('\n');
    output.push_str(&trf!(
        "Run `byk -c print <REQUEST> -h` to see that request's options and arguments.\n",
        "运行 `byk -c print <请求> -h` 查看该请求的选项与参数。\n"
    ));
    output
}

/// 逐请求页：一句话说明、完整用法、这个请求自己的开关。
pub(super) fn request(info: &RequestInfo) -> String {
    let mut output = String::from("\n");
    output.push_str(info.description.get());
    output.push_str(tr!(".\n\n", "。\n\n"));
    let tail = info.usage.get();
    output.push_str(&format!(
        "{} byk -c print {}{}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        info.name,
        if tail.is_empty() {
            String::new()
        } else {
            format!(" {tail}")
        }
    ));
    output.push_str(&table::section(
        tr!("Options:", "选项:"),
        &options(info.name),
    ));
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next();
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    #[test]
    fn index_is_a_flat_request_list() {
        let text = strip_ansi(&index());
        assert!(text.contains("Usage: byk -c print <REQUEST> [ARGS]..."));
        assert!(text.contains("Requests:"), "{text}");
        assert!(text.contains("Run `byk -c print <REQUEST> -h`"), "{text}");
        assert!(!text.contains("Reports"), "{text}");
        assert!(!text.contains("Direct"), "{text}");
        assert!(!text.contains("--json"), "{text}");
    }

    #[test]
    fn every_request_gets_one_row() {
        let text = strip_ansi(&index());
        for info in REQUESTS {
            assert_eq!(
                text.matches(&format!("  {} ", info.name)).count(),
                1,
                "{}",
                info.name
            );
        }
    }

    #[test]
    fn direct_pages_have_no_json() {
        let info = super::super::requests::find("alias").unwrap();
        let text = strip_ansi(&request(info));
        assert!(!text.contains("--json"), "{text}");
    }

    #[test]
    fn report_pages_list_json() {
        for name in ["paths", "check", "resolve"] {
            let info = super::super::requests::find(name).unwrap();
            let text = strip_ansi(&request(info));
            assert!(text.contains("--json"), "{name}: {text}");
        }
    }
}
