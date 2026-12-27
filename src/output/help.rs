//! 内置命令帮助页的通用小件：通用帮助选项。

use crate::i18n::tr;

/// 帮助页的通用选项：内置命令目前只有帮助开关。
pub(crate) fn help_options() -> Vec<(String, &'static str)> {
    vec![(
        "--help, -h".to_string(),
        tr!("Show this help", "显示此帮助"),
    )]
}
