//! `-h` / `--help` 的固定文本，以及 `byk <group>` 的子别名清单。
//!
//! 固定文本不读配置、不扫别名，也不按终端宽度变形：它是一份常量，改一个字都得改
//! 下面的 golden 测试。动态内容都在仪表盘（[`crate::dashboard`]）那一侧。

use colored::Colorize;

use crate::alias_list;
use crate::model::{DEFAULT_DOMAIN, MergedConfig, domain_description};

const TITLE: &str = "A CLI whose commands are aliases";

const USAGE: &str = "byk [OPTIONS] [DOMAIN@NAME | ALIAS] [ARGS]...";

/// 别名区只有一句提示：清单在仪表盘，帮助里不再重复。
const ALIASES_HINT: &str = "Run byk to see them on the dashboard";

fn option_rows() -> Vec<(String, String)> {
    [
        ("--version, -v", "Print version"),
        ("--help, -h", "Print help"),
        ("--paths", "Print CLI paths and file locations"),
        ("--check", "Check alias files for problems"),
    ]
    .into_iter()
    .map(|(label, desc)| (label.to_string(), desc.to_string()))
    .collect()
}

/// `Domains:` 段的四行：`work`、默认域、`special`，以及注册域的形状。
///
/// 描述取自 [`domain_description`]，与首词补全同源，避免两处文案漂移。
fn domain_rows() -> Vec<(String, String)> {
    [
        ("work", domain_description("work", false)),
        (DEFAULT_DOMAIN, domain_description(DEFAULT_DOMAIN, true)),
        ("special", domain_description("special", false)),
        ("domain", "A domain you registered (see special@config)"),
    ]
    .into_iter()
    .map(|(name, desc)| (format!("{name}@<name>"), desc.to_string()))
    .collect()
}

fn lines() -> Vec<String> {
    let mut lines = vec![
        String::new(),
        TITLE.to_string(),
        String::new(),
        format!("{} {}", "Usage:".green().bold(), USAGE),
        String::new(),
    ];

    lines.push("Options:".green().bold().to_string());
    lines.extend(format_options_lines(&option_rows()));
    lines.push(String::new());

    lines.push("Domains:".green().bold().to_string());
    lines.extend(format_options_lines(&domain_rows()));
    lines.push(String::new());

    lines.push("Aliases:".green().bold().to_string());
    lines.push(format!("  {ALIASES_HINT}"));
    lines.push(String::new());

    lines
}

pub fn run() -> i32 {
    for line in lines() {
        println!("{line}");
    }
    0
}

/// 直接执行分组时的子别名清单：标题换成 `Usage:` + 分组路径，子项标题换成
/// `Sub Aliases:`，条目本身与仪表盘共用同一套渲染。
pub fn render_group(path: &str, children: &MergedConfig) {
    let lines = alias_list::render_lines(children);

    println!();
    println!(
        "{} byk {} [SUB_ALIAS] [ARGS]...",
        "Usage:".green().bold(),
        path
    );
    if !lines.is_empty() {
        println!();
        println!("{}", "Sub Aliases:".green().bold());
        for line in &lines {
            println!("{}", line);
        }
    }
    println!();
}

pub(crate) fn format_options_lines(options: &[(String, String)]) -> Vec<String> {
    if options.is_empty() {
        return Vec::new();
    }

    let max_label_len = options
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);

    options
        .iter()
        .map(|(label, desc)| {
            let padded = format!("{:width$}", label, width = max_label_len);
            format!("  {}  {}", padded.cyan().bold(), desc)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 去除 ANSI 转义码，方便断言。
    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                // 跳过整个转义序列，直到遇到字母（m）
                chars.next(); // skip ESC
                if chars.peek() == Some(&'[') {
                    chars.next(); // skip '['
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

    /// 帮助页逐字比对：这份文本是接口，改动必须先改这里。
    #[test]
    fn help_text_is_fixed() {
        let plain: Vec<String> = lines().iter().map(|line| strip_ansi(line)).collect();
        assert_eq!(
            plain,
            vec![
                "",
                "A CLI whose commands are aliases",
                "",
                "Usage: byk [OPTIONS] [DOMAIN@NAME | ALIAS] [ARGS]...",
                "",
                "Options:",
                "  --version, -v  Print version",
                "  --help, -h     Print help",
                "  --paths        Print CLI paths and file locations",
                "  --check        Check alias files for problems",
                "",
                "Domains:",
                "  work@<name>     Alias files in the current directory",
                "  alias@<name>    Alias files under the CLI home",
                "  special@<name>  Special files: config, tap, shell",
                "  domain@<name>   A domain you registered (see special@config)",
                "",
                "Aliases:",
                "  Run byk to see them on the dashboard",
                "",
            ]
        );
    }

    /// 帮助不出现内部程序接口。
    #[test]
    fn help_hides_api_command() {
        let text = lines().join("\n");
        assert!(!text.contains("__api__"));
        assert!(!text.contains("Commands:"));
    }

    #[test]
    fn format_options_empty() {
        assert!(format_options_lines(&[]).is_empty());
    }

    #[test]
    fn format_options_single() {
        let options = vec![("-h, --help".into(), "Print help".into())];
        let result = format_options_lines(&options);
        assert_eq!(result.len(), 1);
        // 去除 ANSI 转义码后检查格式
        let plain = strip_ansi(&result[0]);
        assert_eq!(plain, "  -h, --help  Print help");
    }

    #[test]
    fn format_options_multiple_aligned() {
        let options = vec![
            ("-v, --version".into(), "Print version".into()),
            ("-h, --help".into(), "Print help".into()),
        ];
        let result = format_options_lines(&options);
        assert_eq!(result.len(), 2);
        // 两行的描述起始位置应该对齐
        let first = strip_ansi(&result[0]);
        let second = strip_ansi(&result[1]);
        let first_desc_start = first.find("Print version").unwrap();
        let second_desc_start = second.find("Print help").unwrap();
        assert_eq!(first_desc_start, second_desc_start);
        assert!(first.starts_with("  -v, --version"));
        assert!(second.starts_with("  -h, --help"));
    }

    #[test]
    fn format_options_long_label_alignment() {
        let options = vec![
            ("x".into(), "Short".into()),
            ("very-long-option".into(), "Long option description".into()),
        ];
        let result = format_options_lines(&options);
        assert_eq!(result.len(), 2);
        let first = strip_ansi(&result[0]);
        let second = strip_ansi(&result[1]);
        // Short key "x" should be padded to match "very-long-option"
        let x_pad = first.find("Short").unwrap();
        let long_pad = second.find("Long").unwrap();
        assert_eq!(x_pad, long_pad);
    }

    #[test]
    fn format_options_single_option_no_extra_lines() {
        let options = vec![("--cdn".into(), "Use CDN".into())];
        let result = format_options_lines(&options);
        assert_eq!(result.len(), 1);
        let plain = strip_ansi(&result[0]);
        assert_eq!(plain, "  --cdn  Use CDN");
    }

    #[test]
    fn domain_rows_use_address_form() {
        let labels: Vec<String> = domain_rows().into_iter().map(|(label, _)| label).collect();
        assert_eq!(
            labels,
            [
                "work@<name>",
                "alias@<name>",
                "special@<name>",
                "domain@<name>"
            ]
        );
    }
}
