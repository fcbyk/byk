//! 目录级别名文件检查：只看目录里的 `*.byk.json`，不依赖域或展示标签。

use std::collections::HashSet;
use std::path::PathBuf;

use super::scan::scan_dir_for_check;
use super::{Diagnostic, DiagnosticReport, Level, VarTable};
use crate::utils::path::canonical;

/// 检查多个目录；同一文件被重复扫到时按规范化路径去重，诊断也去重并排序。
pub(crate) fn check_dirs(dirs: &[PathBuf], vars: &VarTable) -> DiagnosticReport {
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut seen_diagnostics: HashSet<(PathBuf, Level, String)> = HashSet::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    for dir in dirs {
        let scan = scan_dir_for_check(dir, vars);
        for path in &scan.seen {
            seen_paths.insert(canonical(path));
        }
        for diagnostic in scan.diagnostics {
            let key = (
                canonical(&diagnostic.path),
                diagnostic.level,
                diagnostic.message.clone(),
            );
            if seen_diagnostics.insert(key) {
                diagnostics.push(diagnostic);
            }
        }
    }

    diagnostics.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.level.cmp(&b.level))
            .then(a.message.cmp(&b.message))
    });

    DiagnosticReport {
        scanned: seen_paths.len(),
        items: diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dirs(paths: &[&std::path::Path]) -> Vec<PathBuf> {
        paths.iter().map(|path| path.to_path_buf()).collect()
    }

    #[test]
    fn checks_multiple_directories_and_reports_key_paths_without_domains() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        fs::write(
            first.path().join(".byk.json"),
            r#"{"dev": {"运行": ["echo ok", 42]}}"#,
        )
        .unwrap();
        fs::write(
            second.path().join("ops.byk.json"),
            r#"{"cmd": {"--cmd": 42}}"#,
        )
        .unwrap();

        let report = check_dirs(&dirs(&[first.path(), second.path()]), &VarTable::new());

        assert_eq!(report.scanned, 2);
        assert_eq!(report.error_count(), 2);
        assert!(report.items.iter().any(|item| {
            item.message
                .contains("key \"dev.运行\": array command may contain only strings; alias ignored")
        }));
        assert!(report.items.iter().any(|item| {
            item.message.contains(
                "key \"cmd\": --cmd must be a string or an array of strings; alias ignored",
            )
        }));
        assert!(
            !report
                .items
                .iter()
                .any(|item| item.message.contains("work@") || item.message.contains("alias@"))
        );
    }

    #[test]
    fn duplicate_directories_are_deduped() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("bad.byk.json"), r#"{"x": {"--cmd": 42}}"#).unwrap();

        let report = check_dirs(&dirs(&[temp.path(), temp.path()]), &VarTable::new());

        assert_eq!(report.scanned, 1);
        assert_eq!(report.error_count(), 1);
    }
}
