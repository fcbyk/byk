//! 新建别名文件的共用流程：准备目标目录并拒绝覆盖。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::builtin::file::io::path::target_path;
use crate::i18n::trf;
use crate::model::{PathLayout, Scope};

/// 新建内容：空 JSON 对象加一个结尾换行。
pub(crate) const EMPTY_ALIAS_FILE: &[u8] = b"{}\n";

pub(crate) fn destination(
    scope: &Scope,
    stem: &str,
    layout: &PathLayout,
) -> Result<PathBuf, String> {
    let base = layout
        .root_of(scope)
        .ok_or_else(|| trf!("Unknown domain: {}", "未知域：{}", scope.name()))?;
    // 命名域的根可能还不存在；`work` 就是当前目录，不需要建
    if !matches!(scope, Scope::Work) {
        fs::create_dir_all(&base).map_err(|e| {
            trf!(
                "Failed to create directory {}: {}",
                "创建目录 {} 失败：{}",
                base.display(),
                e
            )
        })?;
    }
    Ok(target_path(&base, stem))
}

pub(crate) fn ensure_absent(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(trf!(
            "File already exists: {}",
            "文件已存在：{}",
            path.display()
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(trf!(
            "Failed to inspect {}: {}",
            "检查 {} 失败：{}",
            path.display(),
            e
        )),
    }
}

pub(crate) fn create(path: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(trf!(
                "File already exists: {}",
                "文件已存在：{}",
                path.display()
            ));
        }
        Err(e) => {
            return Err(trf!(
                "Failed to create {}: {}",
                "创建 {} 失败：{}",
                path.display(),
                e
            ));
        }
    };

    if let Err(e) = file.write_all(content) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(trf!(
            "Failed to write {}: {}",
            "写入 {} 失败：{}",
            path.display(),
            e
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn create_never_overwrites() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ops.byk.json");
        fs::write(&path, "{\"keep\": true}").unwrap();

        let err = create(&path, EMPTY_ALIAS_FILE).unwrap_err();

        assert_eq!(err, format!("File already exists: {}", path.display()));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"keep\": true}");
    }

    #[test]
    fn create_writes_given_content() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ops.byk.json");

        create(&path, EMPTY_ALIAS_FILE).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
    }
}
