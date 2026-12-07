//! 内置命令：`add`、`remove`、`file`、`print`。
//!
//! 它们不是别名——命中名字就在别名查找之前拦下，没有第二种解释。`add` / `remove`
//! 从 tap 装一个别名文件进默认域并记账；`file` 改三种文件：别名文件、byk 设置、
//! 当前 shell 的启动文件；`print` 只读地打印 byk 知道的事。
//! 名字之后有什么、`-h` 算什么，归各自的模块定。

pub(crate) mod file;
pub(crate) mod installed;
pub(crate) mod print;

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

/// 帮助页 `Command or Aliases:` 段的内容：命令名与一句话说明。
pub(crate) fn commands() -> &'static [(&'static str, &'static str)] {
    COMMANDS
}

pub(crate) fn parse_name(name: &str) -> Option<&'static str> {
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(command, _)| *command)
}

/// 补全说明：命令名自己（`file` → `manage alias files, …`）。
pub(crate) fn describe_name(name: &str) -> Option<&'static str> {
    let name = parse_name(name)?;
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
    let command = parse_name(name)?;
    Some(match command {
        "add" => installed::add(args, layout).map(|()| Outcome::Done),
        "remove" => installed::remove(args, layout).map(|()| Outcome::Done),
        "file" => file::run(args, layout).map(|()| Outcome::Done),
        "print" => print::run(args, layout).map(Outcome::from_code),
        other => unreachable!("unregistered built-in command: {other}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_names_are_resolved() {
        assert_eq!(parse_name("add"), Some("add"));
        assert_eq!(parse_name("remove"), Some("remove"));
        assert_eq!(parse_name("file"), Some("file"));
        // `config` 与 `shell` 现在是 `file` 的目标，不再是命令
        assert_eq!(parse_name("config"), None);
        assert_eq!(parse_name("shell"), None);
        assert_eq!(parse_name("sprout"), None);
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
