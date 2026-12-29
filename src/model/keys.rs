//! 别名文件展示标签的构建规则。
//!
//! 标签文本只有本模块写；它只用于展示、诊断与调用链身份，不能反解回路径。

/// 构建文件标签：`<来源标签>@<stem>`，空 stem 为 `<来源标签>@`。
pub(crate) fn build_file_label(stem: &str, source_label: &str) -> String {
    format!("{}@{}", source_label, stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_label_for_every_source() {
        assert_eq!(build_file_label("", "work"), "work@");
        assert_eq!(build_file_label("", "alias"), "alias@");
        assert_eq!(build_file_label("release", "work"), "work@release");
        assert_eq!(build_file_label("release", "alias"), "alias@release");
    }
}
