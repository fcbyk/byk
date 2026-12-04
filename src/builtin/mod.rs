//! 内置空间：`byk -` 之后的一切。
//!
//! 第一个 token 是命令名，支持最小唯一前缀；后续 token 原样交给命令自己，
//! 不再参与路由。

use colored::Colorize;

use crate::api;
use crate::filecmd::spec::VERBS;
use crate::filecmd::{self, special};
use crate::model::{Command, PathLayout};
use crate::options;
use crate::utils::display;

const USAGE: &str = "byk - <command> [ARGS]...";

/// 名字解析结果：全名优先，其次最小唯一前缀。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Resolution {
    Command(Command),
    /// 前缀同时命中多个命令；带的是完整命令名，供报错列候选。
    Ambiguous(Vec<&'static str>),
    Unknown,
}

/// 空前缀会命中所有命令，必须挡在匹配器之前。
pub(crate) fn resolve(raw: &str) -> Resolution {
    if raw.is_empty() {
        return Resolution::Unknown;
    }
    if let Some(command) = Command::parse(raw) {
        return Resolution::Command(command);
    }

    let mut hits = Command::ALL
        .iter()
        .copied()
        .filter(|command| command.name().starts_with(raw));
    match (hits.next(), hits.next()) {
        (None, _) => Resolution::Unknown,
        (Some(command), None) => Resolution::Command(command),
        (Some(_), Some(_)) => Resolution::Ambiguous(
            Command::ALL
                .iter()
                .map(|command| command.name())
                .filter(|name| name.starts_with(raw))
                .collect(),
        ),
    }
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> i32 {
    let Some(name) = args.first() else {
        return index();
    };
    let rest = &args[1..];

    match resolve(name) {
        Resolution::Command(Command::Help) => index(),
        Resolution::Command(Command::Version) => options::version::run(),
        Resolution::Command(Command::Paths) => options::paths::run(layout),
        Resolution::Command(Command::Check) => {
            if !rest.is_empty() {
                eprintln!("check takes no arguments");
                return 1;
            }
            options::check::run(layout)
        }
        Resolution::Command(Command::Api) => {
            api::dispatch(rest, layout);
            0
        }
        Resolution::Command(name @ (Command::Config | Command::Tap | Command::Shell)) => {
            // 三个特殊文件的语法各归自己，这里只把名字和参数递进去
            match special::run(name.name(), rest, layout) {
                Ok(()) => 0,
                Err(message) => {
                    eprintln!("{}", message);
                    1
                }
            }
        }
        Resolution::Command(Command::File) => file_run(rest, layout),
        Resolution::Ambiguous(matches) => {
            eprintln!(
                "Ambiguous command: {}\nMatches: {}\nHint: write the full name",
                name,
                matches.join(", ")
            );
            1
        }
        Resolution::Unknown => {
            eprintln!(
                "Unknown built-in command: {}\nAvailable: {}",
                name,
                available()
            );
            1
        }
    }
}

/// `byk - file <地址> <动词>`：地址之后的语法与 `byk work@file <动词>` 完全相同。
///
/// 没有地址时给一张动词总表——此时还不知道要动哪个文件，各文件的帮助页列不出来。
fn file_run(args: &[String], layout: &PathLayout) -> i32 {
    let Some(address) = args.first() else {
        return file_index();
    };
    match filecmd::run(address, &args[1..], layout) {
        Some(code) => code,
        None => {
            eprintln!(
                "Not an alias file: {}\nHint: alias files are addressed as <domain>@<name>, e.g. work@ops",
                address
            );
            1
        }
    }
}

fn file_index() -> i32 {
    let rows: Vec<(String, String)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description.to_string()))
        .collect();

    let mut lines = vec![
        String::new(),
        "File commands".green().bold().to_string(),
        String::new(),
        format!(
            "{} byk - file <domain>@<name> [COMMAND] [ARGS]...",
            "Usage:".green().bold()
        ),
        String::new(),
        "Commands:".green().bold().to_string(),
    ];
    lines.extend(display::two_column_lines(&rows, terminal_width()));
    lines.push(String::new());

    for line in lines {
        println!("{line}");
    }
    0
}

/// `byk -` 与 `byk - help` 的同一份输出：只列内置命令，不讲全局用法。
fn index() -> i32 {
    for line in index_lines() {
        println!("{line}");
    }
    0
}

fn index_lines() -> Vec<String> {
    let rows: Vec<(String, String)> = Command::ALL
        .iter()
        .map(|command| {
            (
                command.name().to_string(),
                command.description().to_string(),
            )
        })
        .collect();

    let mut lines = vec![
        String::new(),
        "Built-in commands".green().bold().to_string(),
        String::new(),
        format!("{} {}", "Usage:".green().bold(), USAGE),
        String::new(),
        "Commands:".green().bold().to_string(),
    ];
    lines.extend(display::two_column_lines(&rows, terminal_width()));
    lines.push(String::new());
    lines
}

fn terminal_width() -> usize {
    display::get_terminal_width() as usize
}

fn available() -> String {
    Command::ALL
        .iter()
        .map(|command| command.name())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_names_resolve() {
        assert_eq!(resolve("help"), Resolution::Command(Command::Help));
        assert_eq!(resolve("version"), Resolution::Command(Command::Version));
    }

    #[test]
    fn unique_prefixes_resolve() {
        assert_eq!(resolve("h"), Resolution::Command(Command::Help));
        assert_eq!(resolve("v"), Resolution::Command(Command::Version));
        assert_eq!(resolve("ver"), Resolution::Command(Command::Version));
        assert_eq!(resolve("t"), Resolution::Command(Command::Tap));
    }

    /// `c` 同时是 check 与 config 的首字母：报歧义，不替用户挑一个。
    #[test]
    fn a_shared_prefix_is_ambiguous() {
        assert_eq!(resolve("c"), Resolution::Ambiguous(vec!["check", "config"]));
        assert_eq!(resolve("ch"), Resolution::Command(Command::Check));
        assert_eq!(resolve("co"), Resolution::Command(Command::Config));
    }

    #[test]
    fn empty_prefix_is_not_a_match_all() {
        assert_eq!(resolve(""), Resolution::Unknown);
    }

    #[test]
    fn unknown_names_stay_unknown() {
        assert_eq!(resolve("nope"), Resolution::Unknown);
        assert_eq!(resolve("helpme"), Resolution::Unknown);
    }

    #[test]
    fn every_command_is_reachable_by_its_own_name() {
        for command in Command::ALL {
            assert_eq!(resolve(command.name()), Resolution::Command(*command));
        }
    }
}
