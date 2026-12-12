//! 内置命令：`add`、`config`、`file`、`print`、`remove`、`shell`、`tap`。
//!
//! 它们不占第一词：唯一的入口是全局选项 `-c`，名字不在里面的就当别名
//! 去找。`add` / `remove` 从 tap 装一个别名文件进默认域并记账；`file` 只改别名文件；
//! `config` 改 byk 设置；`tap` 管 tap 仓库；`shell` 管当前 shell 启动文件里的补全块；
//! `print` 只读地打印 byk 知道的事。名字之后有什么、`-h` 算什么，归各自的模块定。

pub(crate) mod config;
pub(crate) mod file;
pub(crate) mod installed;
pub(crate) mod print;
pub(crate) mod shell;
pub(crate) mod tap;

use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

/// 全部内置命令；顺序即补全顺序。
///
/// 表而不是裸 `match`：`byk -c` 的清单、补全、分发都要同一份名单，
/// 各写一遍迟早会不一致。
const COMMANDS: &[(&str, &str)] = &[
    ("add", "add an alias from a tap or a script"),
    ("config", "edit byk's settings"),
    ("file", "edit alias files"),
    ("print", "print what byk knows"),
    ("remove", "remove an alias that add installed"),
    ("shell", "manage shell completion"),
    ("tap", "manage tap repositories"),
];

/// 全部命令与一句话说明：`byk -c` 的清单与补全共用。
pub(crate) fn all() -> &'static [(&'static str, &'static str)] {
    COMMANDS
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
        .map(|(_, description)| *description)
}

/// 补全说明：命令名之后的候选（目标、动词、选项、请求名）。
///
/// `context` 是命令名之后、当前词之前的词：第一个词决定目标或请求，
/// `config set` 与 `work@ops set` 的 `set` 不是同一套动词。
pub(crate) fn describe(command: &str, context: &[String], candidate: &str) -> Option<&'static str> {
    match command {
        "add" | "remove" => installed::describe(candidate),
        "config" => config::describe(candidate),
        "file" => file::describe(context, candidate),
        "print" => print::describe(context, candidate),
        "shell" => shell::describe(candidate),
        "tap" => tap::describe(candidate),
        _ => None,
    }
}

/// `-c` 点名的调用：只在表里找，找不到就报错，不交给别名。
///
/// 名字之后不回退：用户已经明说要内置命令，回落到别名就是在替他改主意。
pub(crate) fn run(name: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    match parse_name(name) {
        Some(command) => dispatch(command, args, layout),
        None => Err(format!(
            "Unknown builtin: {name} (run `byk -c` to list them)"
        )),
    }
}

fn dispatch(command: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    match command {
        "add" => installed::add(args, layout).map(|()| Outcome::Done),
        "config" => config::run(args, layout).map(|()| Outcome::Done),
        "file" => file::run(args, layout).map(|()| Outcome::Done),
        "print" => print::run(args, layout).map(Outcome::from_code),
        "remove" => installed::remove(args, layout).map(|()| Outcome::Done),
        "shell" => shell::run(args, layout).map(|()| Outcome::Done),
        "tap" => tap::run(args, layout).map(|()| Outcome::Done),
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
        fs::write(temp.path().join("byk.config.json"), document).unwrap();
        layout(temp)
    }

    #[test]
    fn names_only_resolve_through_the_table() {
        for name in ["add", "config", "file", "print", "remove", "shell", "tap"] {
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
            vec!["add", "config", "file", "print", "remove", "shell", "tap"]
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

        assert!(run("print", &["paths".into()], &layout).is_ok());
    }

    #[test]
    fn descriptions_come_from_the_same_table() {
        assert_eq!(
            describe_name("add"),
            Some("add an alias from a tap or a script")
        );
        assert_eq!(describe_name("file"), Some("edit alias files"));
        assert_eq!(describe_name("config"), Some("edit byk's settings"));
        assert_eq!(describe_name("sprout"), None);
    }
}
