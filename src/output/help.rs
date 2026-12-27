//! 内置命令帮助与补全的公共小件：通用帮助选项与帮助开关候选。

use crate::i18n::tr;

/// 帮助页的通用选项：内置命令目前只有帮助开关。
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
