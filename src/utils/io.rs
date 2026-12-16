//! 通用标准输出辅助。

use std::io::Write;

use crate::i18n::trf;

/// 写入并刷新 stdout。
pub fn write_stdout(content: &[u8]) -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    stdout
        .write_all(content)
        .and_then(|_| stdout.flush())
        .map_err(|e| trf!("Failed to write output: {}", "写入输出失败：{}", e))
}
