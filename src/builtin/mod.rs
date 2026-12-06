//! 内置命令：`byk file` 与 `byk print`。
//!
//! 它们不是别名——命中名字就在别名查找之前拦下，没有第二种解释。`file` 改三种文件：
//! 别名文件、byk 设置、当前 shell 的启动文件；`print` 只读地打印 byk 知道的事。
//! 名字之后有什么、`-h` 算什么，归各自的模块定。

pub(crate) mod config;
pub(crate) mod file;
pub(crate) mod print;
pub(crate) mod shell;

use colored::Colorize;

use crate::model::PathLayout;
use crate::utils::display::get_display_width;

/// 一个内置命令动词：名字、描述与位置参数片段。
///
/// `usage` 只写参数部分，渲染时自动补上 `[OPTIONS]`，和 `file` 的帮助同形。
pub(crate) struct VerbInfo {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) usage: &'static str,
}

impl VerbInfo {
    /// `Usage: byk <command> <verb> [OPTIONS] <usage>` 的完整一行。
    fn usage_line(&self, base: &str) -> String {
        match self.usage {
            "" => format!("{base} {} [OPTIONS]", self.name),
            usage => format!("{base} {} [OPTIONS] {usage}", self.name),
        }
    }
}

/// 帮助页的通用选项：内置命令的动词目前只有帮助开关。
pub(crate) fn help_options() -> Vec<(String, &'static str)> {
    vec![("--help, -h".to_string(), "Show this help")]
}

/// 两列一组的帮助段；各命令的帮助共用同一份排版。
pub(crate) fn render_section<S: AsRef<str>>(title: &str, entries: &[(String, S)]) -> String {
    let width = entries
        .iter()
        .map(|(name, _)| get_display_width(name))
        .max()
        .unwrap_or(0);

    let mut output = format!("{}\n", title.green().bold());
    for (name, description) in entries {
        output.push_str(&format!(
            "  {}{}  {}\n",
            name.cyan().bold(),
            " ".repeat(width - get_display_width(name)),
            description.as_ref()
        ));
    }
    output
}

/// 逐动词页的公共骨架：描述、命令自己的上下文行、Usage、Options。
///
/// 返回文本停在 Options 段的末尾换行上，调用方还能追加自己的段，最后再补空行。
pub(crate) fn render_verb_page(base: &str, info: &VerbInfo, context: &str) -> String {
    let mut output = String::from("\n");
    output.push_str(info.description);
    output.push_str("\n\n");
    output.push_str(context);
    output.push_str(&format!(
        "{} {}\n\n",
        "Usage:".green().bold(),
        info.usage_line(base)
    ));
    output.push_str(&render_section("Options:", &help_options()));
    output
}

/// 已注册的内置命令；顺序即补全顺序。
///
/// 表而不是裸 `match`：帮助页、补全、分发都要同一份名单，
/// 各写一遍迟早会不一致。
const COMMANDS: &[(&str, &str)] = &[
    ("file", "manage alias files, settings and your shell"),
    ("print", "print what byk knows, without running anything"),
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
        "file" => file::describe(context, candidate),
        "print" => print::describe(context, candidate),
        _ => None,
    }
}

/// 分发一次内置命令调用；未注册的名字返回 `None`，交由别名查找。
///
/// 过了名字这一关就不再回退：后面的错误已经是可直接打印的完整文案。
pub(crate) fn run(name: &str, args: &[String], layout: &PathLayout) -> Option<i32> {
    let command = parse_name(name)?;
    let result = match command {
        "file" => file::run(args, layout).map(|()| 0),
        "print" => print::run(args, layout),
        other => unreachable!("unregistered built-in command: {other}"),
    };
    Some(match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_names_are_resolved() {
        assert_eq!(parse_name("file"), Some("file"));
        // `config` 与 `shell` 现在是 `file` 的目标，不再是命令
        assert_eq!(parse_name("config"), None);
        assert_eq!(parse_name("shell"), None);
        assert_eq!(parse_name("sprout"), None);
    }

    #[test]
    fn descriptions_come_from_the_same_table() {
        assert_eq!(
            describe_name("file"),
            Some("manage alias files, settings and your shell")
        );
        assert_eq!(describe_name("config"), None);
    }

    #[test]
    fn verb_info_appends_the_usage_fragment() {
        let info = VerbInfo {
            name: "get",
            description: "Print one value",
            usage: "<setting>",
        };
        assert_eq!(
            info.usage_line("byk file config"),
            "byk file config get [OPTIONS] <setting>"
        );

        let bare = VerbInfo {
            name: "list",
            description: "Show every setting",
            usage: "",
        };
        assert_eq!(
            bare.usage_line("byk file config"),
            "byk file config list [OPTIONS]"
        );
    }
}
