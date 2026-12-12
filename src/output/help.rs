//! 内置命令帮助页的公共骨架：动词描述、Usage 与 Options。

use colored::Colorize;

use super::table;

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
    pub(crate) fn usage_line(&self, base: &str) -> String {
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
    output.push_str(&table::section("Options:", &help_options()));
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verb_info_appends_the_usage_fragment() {
        let info = VerbInfo {
            name: "get",
            description: "Print one value",
            usage: "<setting>",
        };
        assert_eq!(
            info.usage_line("byk -c file config"),
            "byk -c file config get [OPTIONS] <setting>"
        );

        let bare = VerbInfo {
            name: "list",
            description: "Show every setting",
            usage: "",
        };
        assert_eq!(
            bare.usage_line("byk -c file config"),
            "byk -c file config list [OPTIONS]"
        );
    }
}
