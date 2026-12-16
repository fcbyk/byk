//! 内置命令帮助页的公共骨架：动词描述、Usage 与 Options。

use colored::Colorize;

use super::table;
use crate::i18n::{Text, tr};

/// 一个内置命令动词：名字、描述与位置参数片段。
///
/// `usage` 只写参数部分，渲染时自动补上 `[OPTIONS]`（中文 `[选项]`），和 `file` 的帮助同形。
pub(crate) struct VerbInfo {
    pub(crate) name: &'static str,
    pub(crate) description: Text,
    pub(crate) usage: Text,
}

impl VerbInfo {
    /// `Usage: byk <command> <verb> [OPTIONS] <usage>` 的完整一行。
    pub(crate) fn usage_line(&self, base: &str) -> String {
        let options = tr!("[OPTIONS]", "[选项]");
        let usage = self.usage.get();
        if usage.is_empty() {
            format!("{base} {} {options}", self.name)
        } else {
            format!("{base} {} {options} {usage}", self.name)
        }
    }
}

/// 帮助页的通用选项：内置命令的动词目前只有帮助开关。
pub(crate) fn help_options() -> Vec<(String, &'static str)> {
    vec![(
        "--help, -h".to_string(),
        tr!("Show this help", "显示此帮助"),
    )]
}

/// `-h` / `--help` 的补全候选。
pub(crate) fn help_flag_candidates(partial: &str) -> Vec<String> {
    ["--help", "-h"]
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 动词表里前缀匹配的名字。
pub(crate) fn verb_candidates(verbs: &[VerbInfo], partial: &str) -> Vec<String> {
    verbs
        .iter()
        .map(|info| info.name)
        .filter(|name| name.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 动词后任意位置出现 `-h` / `--help` 时，返回该动词。
///
/// 只认注册过的动词：拼错的动词仍交给分发层报 `Unknown command`，
/// 与先校验动词、再看帮助开关的顺序一致。
pub(crate) fn requested_verb_help(
    verbs: &'static [VerbInfo],
    args: &[String],
) -> Option<&'static VerbInfo> {
    let (verb, rest) = args.split_first()?;
    let info = verbs.iter().find(|info| info.name == verb.as_str())?;
    rest.iter()
        .any(|arg| arg == "-h" || arg == "--help")
        .then_some(info)
}

/// 逐动词页的公共骨架：描述、命令自己的上下文行、Usage、Options。
///
/// 返回文本停在 Options 段的末尾换行上，调用方还能追加自己的段，最后再补空行。
pub(crate) fn render_verb_page(base: &str, info: &VerbInfo, context: &str) -> String {
    let mut output = String::from("\n");
    output.push_str(info.description.get());
    output.push_str("\n\n");
    output.push_str(context);
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        info.usage_line(base)
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &help_options()));
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verb_info_appends_the_usage_fragment() {
        let info = VerbInfo {
            name: "get",
            description: Text {
                en: "Print one value",
                zh: "打印一个值",
            },
            usage: Text::new("<setting>", "<设置项>"),
        };
        assert_eq!(
            info.usage_line("byk -c config"),
            "byk -c config get [OPTIONS] <setting>"
        );

        let bare = VerbInfo {
            name: "list",
            description: Text {
                en: "Show every setting",
                zh: "列出全部设置",
            },
            usage: Text::new("", ""),
        };
        assert_eq!(
            bare.usage_line("byk -c config"),
            "byk -c config list [OPTIONS]"
        );
    }

    #[test]
    fn usage_line_follows_the_language() {
        let info = VerbInfo {
            name: "get",
            description: Text::new("Print one value", "打印一个值"),
            usage: Text::new("<setting>", "<设置项>"),
        };

        crate::i18n::set(crate::i18n::Lang::Zh);
        assert_eq!(
            info.usage_line("byk -c config"),
            "byk -c config get [选项] <设置项>"
        );
        crate::i18n::set(crate::i18n::Lang::En);
    }
}
