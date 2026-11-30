//! 帮助信息渲染（Usage / Options / Domains / Aliases）。
//!
//! `run` 为 -h/--help 回调及无参数时的默认输出。

mod alias_list;
mod banner;

use colored::Colorize;

use crate::model::{Domains, MergedConfig, PathLayout, domain_description};
use crate::resolve;

/// 渲染完整帮助信息（Banner + Usage + Options + Domains + Aliases）。
///
/// `byk`、`byk -h`、`byk --help` 三条入口输出完全一致，banner 在最上方。
/// `show_banner` 来自 `special@config banner`：它只管那个装饰框，扫描出问题时
/// 仍然照常提示——那是诊断，不是装饰。
pub fn run(layout: &PathLayout, options: &[(String, String)], show_banner: bool) -> i32 {
    let loaded = resolve::load_merged_aliases_report(layout);
    let problems = loaded.report.problem_file_count();

    // 顶部空行归这里管：有没有 banner，`Usage` 上方的留白都一样。
    println!();
    if show_banner || problems > 0 {
        banner::render(problems);
        println!();
    }

    render_usage();
    println!();
    render_options(options);
    render_domains(layout);
    alias_list::render(&loaded.merged);

    println!();
    0
}

fn render_usage() {
    println!(
        "{} byk [OPTIONS] [DOMAIN@NAME | ALIAS] [ARGS]...",
        "Usage:".green().bold()
    );
}

/// 直接执行分组时的子别名清单：标题换成 `Usage:` + 分组路径，子项标题换成
/// `Sub Aliases:`，条目本身与 `-h` 的 `Aliases:` 区共用同一套渲染逻辑。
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

fn render_options(options: &[(String, String)]) {
    let lines = format_options_lines(options);
    if lines.is_empty() {
        return;
    }

    println!("{}", "Options:".green().bold());
    for line in &lines {
        println!("{}", line);
    }
}

/// 第一 token 的域清单：内置的 `work` / `special` 拼在注册表两侧，
/// 命名域（含默认域）取自 `layout.domains()`，新增域无需再改这里。
fn render_domains(layout: &PathLayout) {
    let rows = domain_rows(layout.domains());

    println!();
    println!("{}", "Domains:".green().bold());
    for line in format_options_lines(&rows) {
        println!("{}", line);
    }
}

fn domain_rows(domains: &Domains) -> Vec<(String, String)> {
    let default = domains.default_name();
    let mut rows = vec![(
        "work@<name>".to_string(),
        domain_description("work", false).to_string(),
    )];
    for domain in domains.iter() {
        rows.push((
            format!("{}@<name>", domain.name),
            domain_description(&domain.name, domain.name == default).to_string(),
        ));
    }
    rows.push((
        "special@<name>".to_string(),
        domain_description("special", false).to_string(),
    ));
    rows
}

fn format_options_lines(options: &[(String, String)]) -> Vec<String> {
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

    fn default_domains() -> Domains {
        Domains::with_default("alias", std::path::PathBuf::from("/home/u/.byk/alias"))
    }

    #[test]
    fn domain_rows_wrap_builtins_around_the_registry() {
        let rows = domain_rows(&default_domains());
        let labels: Vec<&str> = rows.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels, ["work@<name>", "alias@<name>", "special@<name>"]);
        assert_eq!(rows[1].1, "Alias files under the CLI home");
    }

    #[test]
    fn domain_rows_include_configured_domains() {
        let mut domains = default_domains();
        domains.insert("proj", std::path::PathBuf::from("/work/proj"), true, 0);

        let rows = domain_rows(&domains);
        let labels: Vec<&str> = rows.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "work@<name>",
                "alias@<name>",
                "proj@<name>",
                "special@<name>"
            ]
        );
        assert_eq!(rows[2].1, "Configured file domain");
    }
}
