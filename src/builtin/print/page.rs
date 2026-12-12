//! `print` 的两页帮助：索引页与逐请求页。
//!
//! 索引页按输出形态分组，`--json` 管不管用一眼可见，不必维护一张 flag 矩阵。

use colored::Colorize;

use crate::output::table;

use super::requests::{JSON_OPTION, REQUESTS, RequestInfo, Shape, options};

pub(super) fn index() -> String {
    let mut output = String::from("\n");
    output.push_str(
        "Print what byk knows: where its files are, how an alias resolves, what is broken.\n",
    );
    output.push_str("Never runs an alias and never writes to disk.\n");
    output.push_str(
        "`--json` goes after the request; it is an error on requests with no JSON form.\n\n",
    );
    output.push_str(&format!(
        "{} byk -c print <REQUEST> [OPTIONS] [ARGS]...\n\n",
        "Usage:".green().bold()
    ));

    for shape in [Shape::Report, Shape::Direct] {
        let rows: Vec<(String, String)> = REQUESTS
            .iter()
            .filter(|info| info.shape == shape)
            .map(|info| (info.name.to_string(), info.description.to_string()))
            .collect();
        output.push_str(&table::section(shape.heading(), &rows));
        output.push('\n');
    }

    let mut options = vec![(JSON_OPTION.0.to_string(), JSON_OPTION.1)];
    options.push(("--help, -h".to_string(), "Show this help"));
    options.sort_by(|a, b| a.0.cmp(&b.0));
    output.push_str(&table::section("Options:", &options));
    output.push('\n');
    output
}

/// 逐请求页：一句话说明、完整用法、这个请求自己的开关。
pub(super) fn request(info: &RequestInfo) -> String {
    let mut output = String::from("\n");
    output.push_str(info.description);
    output.push_str(".\n\n");
    output.push_str(&format!(
        "{} byk -c print {}{}\n\n",
        "Usage:".green().bold(),
        info.name,
        if info.usage.is_empty() {
            String::new()
        } else {
            format!(" {}", info.usage)
        }
    ));
    output.push_str(&table::section("Options:", &options(info.name)));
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
