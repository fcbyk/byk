//! `print` 的两页帮助：索引页与逐请求页。
//!
//! 索引页按输出形态分组，`--json` 管不管用一眼可见，不必维护一张 flag 矩阵。

use colored::Colorize;

use crate::i18n::{tr, trf};
use crate::output::table;

use super::requests::{REQUESTS, RequestInfo, Shape, json_option, options};

pub(super) fn index() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Print what byk knows: where its files are, how an alias resolves, what is broken.\n",
        "打印 byk 知道的信息：文件在哪、别名如何解析、哪里出了问题。\n"
    ));
    output.push_str(tr!(
        "Never runs an alias and never writes to disk.\n",
        "从不运行别名，也从不写磁盘。\n"
    ));
    output.push_str(tr!(
        "`--json` goes after the request; it is an error on requests with no JSON form.\n\n",
        "`--json` 写在请求之后；对没有 JSON 形态的请求是错误。\n\n"
    ));
    output.push_str(&trf!(
        "{} byk -c print <REQUEST> [OPTIONS] [ARGS]...\n\n",
        "{} byk -c print <请求> [选项] [参数]...\n\n",
        tr!("Usage:", "用法：").green().bold()
    ));

    for shape in [Shape::Report, Shape::Direct] {
        let rows: Vec<(String, String)> = REQUESTS
            .iter()
            .filter(|info| info.shape == shape)
            .map(|info| (info.name.to_string(), info.description.get().to_string()))
            .collect();
        output.push_str(&table::section(shape.heading(), &rows));
        output.push('\n');
    }

    let (flag, description) = json_option();
    let mut options = vec![(flag.to_string(), description)];
    options.push((
        "--help, -h".to_string(),
        tr!("Show this help", "显示此帮助"),
    ));
    options.sort_by(|a, b| a.0.cmp(&b.0));
    output.push_str(&table::section(tr!("Options:", "选项："), &options));
    output.push('\n');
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
        tr!("Usage:", "用法：").green().bold(),
        info.name,
        if tail.is_empty() {
            String::new()
        } else {
            format!(" {tail}")
        }
    ));
    output.push_str(&table::section(
        tr!("Options:", "选项："),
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
    fn index_groups_by_shape() {
        let text = strip_ansi(&index());
        let reports = text.find("Reports").unwrap();
        let direct = text.find("Direct").unwrap();
        assert!(reports < direct, "{text}");
        assert!(!text.contains("Values"), "{text}");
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
    fn value_and_direct_pages_have_no_json() {
        for name in ["alias", "completion", "candidates"] {
            let info = super::super::requests::find(name).unwrap();
            let text = strip_ansi(&request(info));
            assert!(!text.contains("--json"), "{name}: {text}");
        }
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
