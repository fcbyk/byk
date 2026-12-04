//! 特殊文件命令路由：`special@<name> <args...>`。
//!
//! `work@` / `alias@` 指向别名文件，`special@` 指向别名之外的任何文件（byk 自己的配置、
//! 用户的启动文件）。这一层只认名字，之后的语法——有无动词、`-h` 算什么——归各文件自己定。

pub(crate) mod config;
pub(crate) mod shell;
pub(crate) mod tap;

use colored::Colorize;

use crate::filecmd::spec::is_help_flag;
use crate::model::{PathLayout, Scope};
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;

/// 一个特殊文件动词：名字、描述与位置参数片段。
///
/// `usage` 只写参数部分，渲染时自动补上 `[OPTIONS]`，和 filecmd 的帮助同形。
pub(crate) struct VerbInfo {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) usage: &'static str,
}

impl VerbInfo {
    /// `Usage: byk special@<file> <verb> [OPTIONS] <usage>` 的完整一行。
    fn usage_line(&self, base: &str) -> String {
        match self.usage {
            "" => format!("{base} {} [OPTIONS]", self.name),
            usage => format!("{base} {} [OPTIONS] {usage}", self.name),
        }
    }
}

/// 帮助页的通用选项：special 的动词目前只有帮助开关。
pub(crate) fn help_options() -> Vec<(String, &'static str)> {
    vec![("--help, -h".to_string(), "Show this help")]
}

/// 两列一组的帮助段；三份文件帮助共用同一份排版。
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

/// 逐动词页的公共骨架：描述、文件自己的上下文行、Usage、Options。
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

/// 已注册的特殊文件；顺序即错误提示与补全顺序。
///
/// 表而不是裸 `match`：未知名单、补全、将来的帮助都要同一份名单，
/// 各写一遍迟早会不一致。
const FILES: &[(&str, &str)] = &[
    ("config", "byk settings"),
    ("tap", "tap repositories"),
    ("shell", "shell startup file"),
];

pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(name, _)| *name)
}

/// 把 `special@name` 换成注册表里的名字；未注册或只是 `special@` 时返回 `None`。
pub(crate) fn parse_token(token: &str) -> Option<&'static str> {
    registered(Scope::special_stem(token)?)
}

/// 名字精确命中注册表时返回它的规范写法。
fn registered(name: &str) -> Option<&'static str> {
    FILES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(file, _)| *file)
}

/// 把地址拆成「哪个特殊文件」与「它之后的词」。
///
/// 认两种写法：内置空间的 `- <name> ...`，以及过渡期的 `special@<name> ...`。
/// 补全要按同一套地址判断，所以拆地址这件事放在这里，不各写一遍。
pub(crate) fn split_address(words: &[String]) -> Option<(&'static str, &[String])> {
    let (head, rest) = words.split_first()?;
    if head == "-" {
        let (name, rest) = rest.split_first()?;
        return Some((registered(name)?, rest));
    }
    Some((parse_token(head)?, rest))
}

/// 某个特殊文件的动词表。
///
/// 补全向这里要名单而不是另抄一份：动词是各文件自己定的，抄一份迟早会漏。
pub(crate) fn verbs(name: &str) -> &'static [VerbInfo] {
    match name {
        "config" => config::VERBS,
        "tap" => tap::VERBS,
        "shell" => shell::VERBS,
        _ => &[],
    }
}

/// 补全说明：特殊文件名本身（`- config` → `byk settings`）。
pub(crate) fn describe_file(token: &str) -> Option<&'static str> {
    let name = parse_token(token)?;
    FILES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, description)| *description)
}

/// 补全说明：`name` 文件下的候选（动词、设置名、子命令）。
///
/// 说明归各文件自己管：`config` 与 `tap` 都有 `list`，含义并不相同，
/// 一张全局表查不出正确答案。`context` 是文件 token 之后已经敲过的词——
/// `config domain add` 里的 `add` 和顶层的动词不是一回事。
pub(crate) fn describe(name: &str, context: &[String], candidate: &str) -> Option<&'static str> {
    match name {
        "config" => config::describe(context, candidate),
        "tap" => tap::describe(candidate),
        "shell" => shell::describe(candidate),
        _ => None,
    }
}

/// 分发一次特殊文件调用；返回的错误已是可以直接打印的完整文案。
pub(crate) fn run(stem: &str, args: &[String], layout: &PathLayout) -> Result<(), String> {
    let name = resolve_name(stem)?;
    // 动词后的帮助开关在这里统一拦，三个文件不必各写一遍
    if let Some(info) = requested_verb_help(name, args) {
        return write_stdout(render_verb_help(name, info, layout).as_bytes());
    }

    match name {
        "config" => config::run(args, layout),
        "tap" => tap::run(args, layout),
        "shell" => shell::run(args, layout),
        other => unreachable!("special file {other:?} is registered but not dispatched"),
    }
}

/// 动词后任意位置出现 `-h` / `--help` 时，返回该动词。
///
/// 只认注册过的动词：`- tap bogus -h` 仍交给分发层报 `Unknown command`，
/// 与 filecmd 先校验动词、再看帮助开关的顺序一致。
fn requested_verb_help(name: &str, args: &[String]) -> Option<&'static VerbInfo> {
    let (verb, rest) = args.split_first()?;
    let info = verbs(name).iter().find(|info| info.name == verb.as_str())?;
    rest.iter().any(|arg| is_help_flag(arg)).then_some(info)
}

fn render_verb_help(name: &str, info: &VerbInfo, layout: &PathLayout) -> String {
    match name {
        "config" => config::render_verb_help(info, layout),
        "tap" => tap::render_verb_help(info, layout),
        "shell" => shell::render_verb_help(info),
        other => unreachable!("special file {other:?} is registered but has no help"),
    }
}

/// 把 `special@` 后面那段文字换成注册表里的文件身份。
fn resolve_name(stem: &str) -> Result<&'static str, String> {
    if stem.is_empty() {
        return Err(format!(
            "Missing special file name\nAvailable: {}",
            available()
        ));
    }
    // 点号不是特殊文件名的一部分：带点的名字直接报用法，而不是掉进别名查找。
    if stem.contains('.') {
        return Err(format!(
            "Invalid special file: {:?}\nHint: special files take arguments after a space, e.g. `byk - config banner never`",
            stem
        ));
    }
    FILES
        .iter()
        .find(|(name, _)| *name == stem)
        .map(|(name, _)| *name)
        .ok_or_else(|| {
            format!(
                "Unknown special file: {:?}\nAvailable: {}",
                stem,
                available()
            )
        })
}

fn available() -> String {
    names()
        .map(|name| format!("{}{}", Scope::Special.token(), name))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_registered_name() {
        assert_eq!(resolve_name("config").unwrap(), "config");
    }

    #[test]
    fn rejects_empty_name_with_available_list() {
        let err = resolve_name("").unwrap_err();
        assert!(err.starts_with("Missing special file name"), "{err}");
        assert!(err.contains("special@config"), "{err}");
    }

    #[test]
    fn rejects_unknown_name_with_available_list() {
        let err = resolve_name("confg").unwrap_err();
        assert!(err.starts_with("Unknown special file: \"confg\""), "{err}");
        assert!(err.contains("Available: special@config"), "{err}");
    }

    #[test]
    fn dotted_name_gets_a_rewrite_hint() {
        let err = resolve_name("config.set").unwrap_err();
        assert!(
            err.starts_with("Invalid special file: \"config.set\""),
            "{err}"
        );
        assert!(err.contains("byk - config banner never"), "{err}");
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn help_after_a_registered_verb_is_intercepted() {
        assert_eq!(
            requested_verb_help("tap", &args(&["add", "-h"]))
                .unwrap()
                .name,
            "add"
        );
        // 任意位置都认，和 filecmd 一致
        assert_eq!(
            requested_verb_help("config", &args(&["set", "banner", "--help"]))
                .unwrap()
                .name,
            "set"
        );
    }

    #[test]
    fn help_after_an_unknown_verb_is_left_to_dispatch() {
        assert!(requested_verb_help("tap", &args(&["bogus", "-h"])).is_none());
        // 文件级的 `-h` 仍归各文件的裸调用/首个词处理
        assert!(requested_verb_help("tap", &args(&["-h"])).is_none());
    }
}
