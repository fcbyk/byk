//! 内置命令：`check`、`config`、`completion`、`file`、`hash`、`list`、`paths`、`resolve`、`skill`。
//!
//! 它们不占第一词：唯一的入口是全局选项 `-c`，名字不在里面的就当别名
//! 去找。`check` 检查别名文件；`file` 只改别名文件；`config` 改 byk 设置；
//! `hash` 管完整性哈希锁；`skill` 装内嵌的 agent skill；`completion` 管当前
//! shell 的补全集成；`list` 列出合并空间的别名；`paths` 打印 CLI 主目录里的位置；
//! `resolve` 只读地显示别名会执行什么。名字之后有什么、`-h` 算什么，归各自的模块定。

pub(crate) mod check;
pub(crate) mod completion;
pub(crate) mod config;
pub(crate) mod file;
pub(crate) mod hash;
pub(crate) mod list;
pub(crate) mod paths;
pub(crate) mod resolve;
pub(crate) mod skill;

use crate::i18n::{Text, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

/// 全部内置命令；顺序即补全顺序。
///
/// 表而不是裸 `match`：`byk -c` 的清单、补全、分发都要同一份名单，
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
        "file",
        Text {
            en: "edit alias files",
            zh: "编辑别名文件",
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
];

/// 全部命令与一句话说明：`byk -c` 的清单与补全共用。
pub(crate) fn all() -> Vec<(&'static str, &'static str)> {
    COMMANDS
        .iter()
        .map(|(name, description)| (*name, description.get()))
        .collect()
}

/// 名字在不在表里。`-c` 与补全用它判断一个词是不是命令名。
pub(crate) fn parse_name(name: &str) -> Option<&'static str> {
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(command, _)| *command)
}

/// 补全说明：命令名自己（`file` → `edit byk's files`）。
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
        "file" => file::describe(candidate),
        "hash" => hash::describe(candidate),
        "list" => list::describe(candidate),
        "paths" => paths::describe(candidate),
        "resolve" => resolve::describe(candidate),
        "skill" => skill::describe(candidate),
        _ => None,
    }
}

/// `-c` 点名的调用：只在表里找，找不到就报错，不交给别名。
///
/// 名字之后不回退：用户已经明说要内置命令，回落到别名就是在替他改主意。
pub(crate) fn run(name: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    match parse_name(name) {
        Some(command) => dispatch(command, args, layout),
        None => Err(trf!(
            "Unknown builtin: {} (run `byk -c` to list them)",
            "未知内置命令：{}（运行 `byk -c` 查看列表）",
            name
        )),
    }
}

fn dispatch(command: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    match command {
        "check" => check::run(args, layout).map(Outcome::from_code),
        "completion" => completion::run(args, layout).map(|()| Outcome::Done),
        "config" => config::run(args, layout).map(|()| Outcome::Done),
        "file" => file::run(args, layout).map(|()| Outcome::Done),
        "hash" => hash::run(args, layout).map(Outcome::from_code),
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
            "file",
            "hash",
            "list",
            "paths",
            "resolve",
            "skill",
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
                "file",
                "hash",
                "list",
                "paths",
                "resolve",
                "skill"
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
        assert_eq!(error, "Unknown builtin: nope (run `byk -c` to list them)");
    }

    #[test]
    fn known_names_run_what_the_table_has() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(run("paths", &[], &layout).is_ok());
    }

    #[test]
    fn descriptions_come_from_the_same_table() {
        assert_eq!(describe_name("completion"), Some("manage shell completion"));
        assert_eq!(describe_name("file"), Some("edit alias files"));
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
