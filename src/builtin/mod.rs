//! 内置命令：`add`、`remove`、`file`、`print`。
//!
//! 它们不是别名——命中名字就在别名查找之前拦下，没有第二种解释。`add` / `remove`
//! 从 tap 装一个别名文件进默认域并记账；`file` 改三种文件：别名文件、byk 设置、
//! 当前 shell 的启动文件；`print` 只读地打印 byk 知道的事。
//! 名字之后有什么、`-h` 算什么，归各自的模块定。

pub(crate) mod file;
pub(crate) mod installed;
pub(crate) mod print;

use serde_json::Value;

use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

/// 已注册的内置命令；顺序即补全顺序。
///
/// 表而不是裸 `match`：帮助页、补全、分发都要同一份名单，
/// 各写一遍迟早会不一致。
const COMMANDS: &[(&str, &str)] = &[
    ("add", "add an alias from a tap or a script"),
    ("file", "edit byk's files"),
    ("print", "print what byk knows"),
    ("remove", "remove an alias that add installed"),
];

/// 装包类命令默认关着：名字、帮助、补全都不出现，设置项为真才算注册。
///
/// 往磁盘装东西的功能该由用户自己打开，不该装完就摆在那儿等着被敲错。
const OPT_IN: &[(&str, &str)] = &[("add", "command.add"), ("remove", "command.remove")];

/// 这个命令此刻是否注册；不需要手动开启的一律算注册。
fn enabled(name: &str, layout: &PathLayout) -> bool {
    match OPT_IN.iter().find(|(command, _)| *command == name) {
        Some((_, setting)) => layout.config().value(setting) == Some(Value::Bool(true)),
        None => true,
    }
}

/// 帮助页 `Command or Aliases:` 段的内容：注册了的命令名与一句话说明。
pub(crate) fn commands(layout: &PathLayout) -> Vec<(&'static str, &'static str)> {
    COMMANDS
        .iter()
        .filter(|(name, _)| enabled(name, layout))
        .map(|(name, description)| (*name, *description))
        .collect()
}

/// 表里全部命令，不按设置过滤：`byk -c` 的清单回答的是「有哪些、怎么打开」，
/// 不是「现在能敲哪个」——关着的命令照样列出来，用到时再报设置名。
pub(crate) fn all() -> &'static [(&'static str, &'static str)] {
    COMMANDS
}

/// 名字在不在表里：只认表，不看设置。路由层要用它决定「这个词是不是命令」。
pub(crate) fn parse_name(name: &str) -> Option<&'static str> {
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(command, _)| *command)
}

/// 此刻真正能命中的命令：在表里，而且已经注册。
///
/// 关着的 `add` / `remove` 让出名字，这个词回到别名查找。
pub(crate) fn active(name: &str, layout: &PathLayout) -> Option<&'static str> {
    parse_name(name).filter(|command| enabled(command, layout))
}

/// 补全说明：命令名自己（`file` → `edit byk's files`）。
///
/// 不看设置：调用方只会问已经出现在候选里的名字。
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
        "file" => file::describe(context, candidate),
        "print" => print::describe(context, candidate),
        _ => None,
    }
}

/// 分发一次内置命令调用；未注册的名字返回 `None`，交由别名查找。
///
/// 过了名字这一关就不再回退：错误已经是一条可直接打印的完整文案，交给调用方输出。
pub(crate) fn run(name: &str, args: &[String], layout: &PathLayout) -> Option<CommandResult> {
    let command = active(name, layout)?;
    Some(dispatch(command, args, layout))
}

/// `-c` 点名的调用：只在表里找，找不到或没开启都报错，不交给别名。
///
/// 与 [`run`] 的差别只有这一点——用户已经明说要内置命令，回落到别名就是在替他改主意。
pub(crate) fn run_explicit(name: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    let Some(command) = parse_name(name) else {
        return Err(format!(
            "Unknown builtin: {name} (run `byk -c` to list them)"
        ));
    };

    match (enabled(command, layout), setting_of(command)) {
        (false, Some(key)) => Err(format!(
            "Builtin {command} is off: byk file config set {key} true"
        )),
        _ => dispatch(command, args, layout),
    }
}

/// 装包类命令对应的设置键；其余命令没有开关。
fn setting_of(name: &str) -> Option<&'static str> {
    OPT_IN
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(_, setting)| *setting)
}

fn dispatch(command: &str, args: &[String], layout: &PathLayout) -> CommandResult {
    match command {
        "add" => installed::add(args, layout).map(|()| Outcome::Done),
        "remove" => installed::remove(args, layout).map(|()| Outcome::Done),
        "file" => file::run(args, layout).map(|()| Outcome::Done),
        "print" => print::run(args, layout).map(Outcome::from_code),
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

    fn names(layout: &PathLayout) -> Vec<&'static str> {
        commands(layout)
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
    }

    #[test]
    fn registered_names_are_resolved() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(active("file", &layout), Some("file"));
        assert_eq!(active("print", &layout), Some("print"));
        // `config` 与 `shell` 现在是 `file` 的目标，不再是命令
        assert_eq!(active("config", &layout), None);
        assert_eq!(active("shell", &layout), None);
        assert_eq!(active("sprout", &layout), None);
    }

    #[test]
    fn installing_commands_stay_off_until_enabled() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        // 表里有，但没注册：名字让给别名查找
        assert_eq!(parse_name("add"), Some("add"));
        assert_eq!(active("add", &layout), None);
        assert_eq!(active("remove", &layout), None);
        assert_eq!(names(&layout), vec!["file", "print"]);
    }

    #[test]
    fn the_setting_registers_each_installing_command() {
        let temp = tempfile::tempdir().unwrap();
        let layout = with_config(&temp, r#"{"command": {"add": true}}"#);

        assert_eq!(active("add", &layout), Some("add"));
        assert_eq!(active("remove", &layout), None);
        assert_eq!(names(&layout), vec!["add", "file", "print"]);
    }

    #[test]
    fn explicit_names_never_fall_back_and_name_the_setting_that_is_off() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        // 名字不在表里：报未知，而不是交给别名
        let Err(error) = run_explicit("nope", &[], &layout) else {
            panic!("an unknown name must not run");
        };
        assert!(error.starts_with("Unknown builtin: nope"));

        // 在表里但关着：报设置名，别让用户以为拼错了
        let Err(error) = run_explicit("add", &[], &layout) else {
            panic!("a disabled command must not run");
        };
        assert_eq!(
            error,
            "Builtin add is off: byk file config set command.add true"
        );
    }

    #[test]
    fn explicit_names_run_what_the_table_has() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(run_explicit("print", &["paths".into()], &layout).is_ok());
    }

    #[test]
    fn descriptions_come_from_the_same_table() {
        assert_eq!(
            describe_name("add"),
            Some("add an alias from a tap or a script")
        );
        assert_eq!(describe_name("file"), Some("edit byk's files"));
        assert_eq!(describe_name("config"), None);
    }
}
