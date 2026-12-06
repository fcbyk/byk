//! 内置命令路由：`byk file` / `byk config` / `byk shell`。
//!
//! 它们不是别名——命中名字就在别名查找之前拦下，没有第二种解释。`file` 管一个别名
//! 文件，另外两个管 byk 自己的设置与 shell 启动文件。名字之后有没有动词、`-h`
//! 算什么，归各命令自己的模块定。

pub(crate) mod config;
pub(crate) mod file;
pub(crate) mod shell;

use colored::Colorize;

use crate::builtin::file::spec::is_help_flag;
use crate::model::PathLayout;
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;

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
pub(crate) fn render_section(title: &str, entries: &[(String, &'static str)]) -> String {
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
            description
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
    ("config", "byk settings"),
    ("file", "manage alias files"),
    ("shell", "shell startup file"),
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

/// 某个内置命令的动词表。
///
/// 补全向这里要名单而不是另抄一份：动词是各命令自己定的，抄一份迟早会漏。
/// `file` 不在这张表里——它的第一个词是目标文件，语法由 [`file::run`] 自己解释。
pub(crate) fn verbs(name: &str) -> &'static [VerbInfo] {
    match name {
        "config" => config::VERBS,
        "shell" => shell::VERBS,
        _ => &[],
    }
}

/// 补全说明：命令名自己（`config` → `byk settings`）。
pub(crate) fn describe_name(name: &str) -> Option<&'static str> {
    let name = parse_name(name)?;
    COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(_, description)| *description)
}

/// 补全说明：`name` 命令下的候选（动词、设置名、子命令）。
///
/// 说明归各命令自己管：`config` 与 `shell` 都有 `list` 之类的动词，含义并不相同，
/// 一张全局表查不出正确答案。`context` 是命令名之后已经敲过的词——
/// `config domain add` 里的 `add` 和顶层的动词不是一回事。
pub(crate) fn describe(name: &str, context: &[String], candidate: &str) -> Option<&'static str> {
    match name {
        "config" => config::describe(context, candidate),
        "file" => file::describe(candidate),
        "shell" => shell::describe(candidate),
        _ => None,
    }
}

/// 分发一次内置命令调用；未注册的名字返回 `None`，交由别名查找。
///
/// 过了名字这一关就不再回退：后面的错误已经是可直接打印的完整文案。
pub(crate) fn run(name: &str, args: &[String], layout: &PathLayout) -> Option<i32> {
    let name = parse_name(name)?;
    let result = dispatch(name, args, layout);
    Some(match result {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{}", message);
            1
        }
    })
}

fn dispatch(name: &str, args: &[String], layout: &PathLayout) -> Result<(), String> {
    // `file` 的第一个词是目标文件而不是动词：帮助与动词都交给它自己解释
    if name == "file" {
        return file::run(args, layout);
    }

    // 动词后的帮助开关在这里统一拦，各命令不必各写一遍
    if let Some(info) = requested_verb_help(name, args) {
        return write_stdout(render_verb_help(name, info, layout).as_bytes());
    }

    match name {
        "config" => config::run(args, layout),
        "shell" => shell::run(args, layout),
        other => unreachable!("built-in {other:?} is registered but not dispatched"),
    }
}

/// 动词后任意位置出现 `-h` / `--help` 时，返回该动词。
///
/// 只认注册过的动词：`byk config bogus -h` 仍交给分发层报 `Unknown command`，
/// 与 `file` 先校验动词、再看帮助开关的顺序一致。
fn requested_verb_help(name: &str, args: &[String]) -> Option<&'static VerbInfo> {
    let (verb, rest) = args.split_first()?;
    let info = verbs(name).iter().find(|info| info.name == verb.as_str())?;
    rest.iter().any(|arg| is_help_flag(arg)).then_some(info)
}

fn render_verb_help(name: &str, info: &VerbInfo, layout: &PathLayout) -> String {
    match name {
        "config" => config::render_verb_help(info, layout),
        "shell" => shell::render_verb_help(info),
        other => unreachable!("built-in {other:?} is registered but has no help"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn registered_names_are_resolved() {
        assert_eq!(parse_name("config"), Some("config"));
        assert_eq!(parse_name("file"), Some("file"));
        assert_eq!(parse_name("shell"), Some("shell"));
        assert_eq!(parse_name("sprout"), None);
    }

    #[test]
    fn help_after_a_registered_verb_is_intercepted() {
        // 任意位置都认，和 `file` 一致
        assert_eq!(
            requested_verb_help("config", &args(&["set", "banner", "--help"]))
                .unwrap()
                .name,
            "set"
        );
    }

    #[test]
    fn help_after_an_unknown_verb_is_left_to_dispatch() {
        assert!(requested_verb_help("config", &args(&["bogus", "-h"])).is_none());
        // 命令级的 `-h` 仍归各命令的裸调用处理
        assert!(requested_verb_help("config", &args(&["-h"])).is_none());
    }
}
