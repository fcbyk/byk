//! 依赖目录的卸载、改名、删除与 stale 提示。

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use crate::deps::GITIGNORE;

/// 删除整个依赖目录；删完后收掉空的 `.byk_deps` 容器。
pub(crate) fn remove_all(deps_dir: &Path) -> Result<(), String> {
    fs::remove_dir_all(deps_dir)
        .map_err(|e| format!("Failed to remove {}: {}", deps_dir.display(), e))?;
    prune_root(deps_dir);
    Ok(())
}

/// 叶子删完后收掉空容器：`.byk_deps` 里只剩我们的 `.gitignore` 时，连它一起删，
/// 别把空目录留给项目。外层目录属于用户，不碰。
fn prune_root(deps_dir: &Path) {
    let Some(root) = deps_dir.parent() else {
        return;
    };
    let only_gitignore = fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .all(|entry| entry.file_name() == OsStr::new(GITIGNORE))
        })
        .unwrap_or(false);
    if !only_gitignore {
        return;
    }

    let _ = fs::remove_file(root.join(GITIGNORE));
    let _ = fs::remove_dir(root);
}

/// `rename` 成功后把依赖目录一起改名；目录不存在时静默跳过。
pub(crate) fn rename_dir(from: &Path, to: &Path) {
    if !from.is_dir() {
        return;
    }
    if let Err(e) = fs::rename(from, to) {
        eprintln!(
            "Warning: cannot move the dependency directory {}: {}",
            from.display(),
            e
        );
        return;
    }
    eprintln!("Moved {} to {}", from.display(), to.display());
}

/// `destroy` 成功后删除依赖目录；目录不存在时静默跳过。
pub(crate) fn remove_dir(dir: &Path) {
    if !dir.is_dir() {
        return;
    }
    if let Err(e) = fs::remove_dir_all(dir) {
        eprintln!(
            "Warning: cannot remove the dependency directory {}: {}",
            dir.display(),
            e
        );
        return;
    }
    prune_root(dir);
    eprintln!("Removed {}", dir.display());
}
