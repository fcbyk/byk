//! 内置命令：`check`、`config`、`completion`、`curl`、`hash`、`help`、`list`、`paths`、`resolve`、`skill`。
//!
//! 它们以 `.` 开头的首词进入（`byk .check`），不占普通词：别名 key 禁止 `.`，
//! 所以 `.` 开头的词不可能是别名。`check` 检查别名文件；`config` 改 byk 设置；
//! `hash` 管完整性哈希锁；`help` 列全部内置命令；`skill` 装内嵌的 agent skill；
//! `completion` 管当前 shell 的补全集成；`curl` 按 byk 的代理设置运行系统 curl；
//! `list` 列出合并空间的别名；`paths` 打印 CLI 主目录里的位置；`resolve` 只读地
//! 显示别名会执行什么。名字之后有什么、`-h` 算什么，归各自的模块定。

pub(crate) mod check;
pub(crate) mod completion;
pub(crate) mod config;
pub(crate) mod curl;
pub(crate) mod file;
pub(crate) mod hash;
pub(crate) mod list;
pub(crate) mod paths;
pub(crate) mod resolve;
pub(crate) mod skill;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};
use crate::output;

/// 全部内置命令；顺序即补全顺序。
///
/// 表而不是裸 `match`：`byk .help` 的清单、补全、分发都要同一份名单，
/// 各写一遍迟早会不一致。
const COMMANDS: &[(&str, Text)] = &[
    (
        "check",
        Text {
            en: "check alias files for problems",
            zh: "检查别名文件的问题",
        },
    ),
    (
        "config",
        Text {
            en: "edit byk's settings",
            zh: "编辑 byk 的设置",
        },
    ),
    (
        "completion",
        Text {
            en: "manage shell completion",
            zh: "管理 shell 补全",
        },
    ),
    (
        "curl",
        Text {
            en: "run curl through byk's proxy settings",
            zh: "按 byk 的代理设置运行 curl",
        },
    ),
    (
        "hash",
        Text {
            en: "manage the alias integrity hash lock",
            zh: "管理别名完整性哈希锁",
        },
    ),
    (
        "list",
        Text {
            en: "list aliases in the merge space",
            zh: "列出合并空间里的别名",
        },
    ),
    (
        "paths",
        Text {
            en: "print the directories byk uses",
            zh: "打印 byk 使用的目录",
        },
    ),
    (
        "resolve",
        Text {
            en: "show what an alias would run",
            zh: "显示别名会执行什么",
        },
    ),
    (
        "skill",
        Text {
            en: "install or print the agent skill",
            zh: "安装或打印 agent skill",
        },
    ),
    (
        "help",
        Text {
            en: "show the builtin commands",
            zh: "显示内置命令列表",
        },
    ),
];

/// 全部命令与一句话说明：`byk .help` 的清单与补全共用。
pub(crate) fn all() -> Vec<(&'static str, &'static str)> {
    COMMANDS
        .iter()
        .map(|(name, description)| (*name, description.get()))
        .collect()
}

/// 名字在不在表里。`.command` 与补全用它判断一个词是不是命令名。
pub(crate) fn parse_name(name: &str) -> Option<&'static str> {
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(command, _)| *command)
}

/// `.command` 的命名解析：全名优先，没命中再按最小唯一前缀。
///
/// 与域名的规矩一致：写了全名就命中自己，不跟更长的名字抢前缀；歧义与未知
/// 都返回 `None`，由 [`ambiguous_name`] 区分两者。
pub(crate) fn resolve_name(name: &str) -> Option<&'static str> {
    if let Some(command) = parse_name(name) {
        return Some(command);
    }

    let mut hit: Option<&'static str> = None;
    for (command, _) in COMMANDS {
        if command.starts_with(name) {
            if hit.is_some() {
                return None;
            }
            hit = Some(*command);
        }
    }
    hit
}

/// 名字同时是多个命令的前缀时返回这些候选，供报错列出来。
pub(crate) fn ambiguous_name(name: &str) -> Option<Vec<&'static str>> {
    if parse_name(name).is_some() {
        return None;
    }
    let matches: Vec<&'static str> = COMMANDS
        .iter()
        .map(|(command, _)| *command)
        .filter(|command| command.starts_with(name))
        .collect();
    (matches.len() > 1).then_some(matches)
}

/// 补全说明：命令名自己（`hash` → `manage the alias integrity hash lock`）。
pub(crate) fn describe_name(name: &str) -> Option<&'static str> {
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(_, description)| description.get())
}

/// 补全说明：命令名之后的候选（目标、动词、选项）。
pub(crate) fn describe(command: &str, candidate: &str) -> Option<&'static str> {
    match command {
        "check" => check::describe(candidate),
        "completion" => completion::describe(candidate),
        "config" => config::describe(candidate),
        "curl" => curl::describe(candidate),
        "hash" => hash::describe(candidate),
        "list" => list::describe(candidate),
        "paths" => paths::describe(candidate),
        "resolve" => resolve::describe(candidate),
        "skill" => skill::describe(candidate),
        _ => None,
    }
}

/// `.command` 点名的调用：只在表里找，找不到就报错，不交给别名。
///
/// 名字之后不回退：用户已经明说是内置命令，回落到别名就是在替他改主意。
/// 空名字（`byk .`）与 `.help` 同义。
pub(crate) fn run(name: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    if name.is_empty() {
        return dispatch("help", &[], layout);
    }
    match resolve_name(name) {
        Some(command) => dispatch(command, args, layout),
        None => match ambiguous_name(name) {
            Some(matches) => Err(trf!(
                "Ambiguous command: {} (matches: {})\nHint: write the full name",
                "命令有歧义：{}（匹配：{}）\n提示：写出完整名称",
                name,
                matches
                    .iter()
                    .map(|name| format!(".{name}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            None => Err(trf!(
                "Unknown command: {} (run `byk .help` to list them)",
                "未知命令：{}（运行 `byk .help` 查看列表）",
                name
            )),
        },
    }
}

/// `.help`：内置命令表。这个阶段不收参数，`-h` / `--help` 与不带参数同义。
fn help_command(args: &[String]) -> CommandResult {
    match args {
        [] => {
            output::page::render_command_usage(&all());
            Ok(Outcome::Done)
        }
        [only] if only == "-h" || only == "--help" => {
            output::page::render_command_usage(&all());
            Ok(Outcome::Done)
        }
        _ => Err(tr!("help takes no arguments", "help 不接受参数").to_string()),
    }
}

fn dispatch(command: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    match command {
        "check" => check::run(args, layout).map(Outcome::from_code),
        "completion" => completion::run(args, layout).map(|()| Outcome::Done),
        "config" => config::run(args, layout).map(|()| Outcome::Done),
        "curl" => curl::run(args),
        "hash" => hash::run(args, layout).map(Outcome::from_code),
        "help" => help_command(args),
        "list" => list::run(args, layout).map(|()| Outcome::Done),
        "paths" => paths::run(args, layout).map(|()| Outcome::Done),
        "resolve" => resolve::run(args, layout).map(|()| Outcome::Done),
        "skill" => skill::run(args, layout).map(|()| Outcome::Done),
        other => unreachable!("unregistered built-in command: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn with_config(temp: &tempfile::TempDir, document: &str) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        fs::write(temp.path().join("cli").join("byk.config.json"), document).unwrap();
        layout(temp)
    }

    #[test]
    fn names_only_resolve_through_the_table() {
        for name in [
            "check",
            "config",
            "completion",
            "curl",
            "hash",
            "list",
            "paths",
            "resolve",
            "skill",
            "help",
        ] {
            assert_eq!(parse_name(name), Some(name));
        }
        // 名字不在表里就没有命令这一档：仍然是一个普通的别名词
        assert_eq!(parse_name("sprout"), None);
    }

    #[test]
    fn every_command_is_listed_whatever_the_settings_say() {
        // 名字不再被占用，也就没有「关着」这一说：清单与设置无关
        let temp = tempfile::tempdir().unwrap();
        let _ = with_config(&temp, r#"{"tap": {"default": "a/b"}}"#);

        let names: Vec<&str> = all().iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                "check",
                "config",
                "completion",
                "curl",
                "hash",
                "list",
                "paths",
                "resolve",
                "skill",
                "help"
            ]
        );
    }

    #[test]
    fn unknown_names_never_fall_back() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let Err(error) = run("nope", &[], &layout) else {
            panic!("an unknown name must not run");
        };
        assert_eq!(
            error,
            "Unknown command: nope (run `byk .help` to list them)"
        );
    }

    #[test]
    fn known_names_run_what_the_table_has() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(run("paths", &[], &layout).is_ok());
    }

    #[test]
    fn unique_prefixes_resolve_to_their_command() {
        for (typed, command) in [
            ("ch", "check"),
            ("con", "config"),
            ("com", "completion"),
            ("cu", "curl"),
            ("ha", "hash"),
            ("he", "help"),
            ("l", "list"),
            ("p", "paths"),
            ("r", "resolve"),
            ("s", "skill"),
        ] {
            assert_eq!(resolve_name(typed), Some(command), "{typed}");
        }
    }

    #[test]
    fn a_unique_prefix_dispatches_like_the_full_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(run("p", &[], &layout).is_ok());
    }

    #[test]
    fn ambiguous_prefix_reports_the_candidates() {
        assert_eq!(resolve_name("c"), None);
        assert_eq!(
            ambiguous_name("c"),
            Some(vec!["check", "config", "completion", "curl"])
        );
        assert_eq!(resolve_name("h"), None);
        assert_eq!(ambiguous_name("h"), Some(vec!["hash", "help"]));
        assert_eq!(resolve_name("co"), None);
        assert_eq!(ambiguous_name("co"), Some(vec!["config", "completion"]));
        // 全名与唯一前缀都不是歧义
        assert_eq!(ambiguous_name("check"), None);
        assert_eq!(ambiguous_name("com"), None);
    }

    #[test]
    fn ambiguous_prefix_is_reported_instead_of_unknown() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let Err(error) = run("co", &[], &layout) else {
            panic!("an ambiguous name must not run");
        };
        assert_eq!(
            error,
            "Ambiguous command: co (matches: .config, .completion)\nHint: write the full name"
        );
    }

    #[test]
    fn descriptions_come_from_the_same_table() {
        assert_eq!(describe_name("completion"), Some("manage shell completion"));
        assert_eq!(describe_name("config"), Some("edit byk's settings"));
        assert_eq!(
            describe_name("paths"),
            Some("print the directories byk uses")
        );
        assert_eq!(
            describe_name("resolve"),
            Some("show what an alias would run")
        );
        assert_eq!(describe_name("sprout"), None);
    }
}
