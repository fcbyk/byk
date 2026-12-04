//! 内置空间：`byk -` 之后的一切。
//!
//! 第一个 token 是命令名，支持最小唯一前缀；后续 token 原样交给命令自己，
//! 不再参与路由。

use colored::Colorize;

use crate::api;
use crate::model::PathLayout;
use crate::options;

const USAGE: &str = "byk - <command> [ARGS]...";

/// 内置一级命令；`ALL` 的顺序即 `byk -` 索引的输出顺序。
///
/// 人能直接用的排前面，程序接口排后面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Help,
    Version,
    Paths,
    Check,
    Api,
}

impl Command {
    pub(crate) const ALL: &'static [Command] = &[
        Command::Help,
        Command::Version,
        Command::Paths,
        Command::Check,
        Command::Api,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Help => "help",
            Self::Version => "version",
            Self::Paths => "paths",
            Self::Check => "check",
            Self::Api => "api",
        }
    }

    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Help => "List the built-in commands",
            Self::Version => "Print version",
            Self::Paths => "Print CLI paths and file locations",
            Self::Check => "Check alias files for problems",
            Self::Api => "Read-only interface for programs",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|command| command.name() == raw)
    }
}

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
        Resolution::Ambiguous(matches) => {
            eprintln!(
                "Ambiguous command: {}\nMatches: {}\nHint: write the full name",
                name,
                matches.join(", ")
            );
            1
        }
        Resolution::Unknown => {
            let available: Vec<&str> = Command::ALL.iter().map(|command| command.name()).collect();
            eprintln!(
                "Unknown built-in command: {}\nAvailable: {}",
                name,
                available.join(", ")
            );
            1
        }
    }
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
    lines.extend(options::help::format_options_lines(&rows));
    lines.push(String::new());
    lines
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
