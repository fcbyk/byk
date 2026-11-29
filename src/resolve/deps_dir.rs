//! 别名文件的依赖目录：deps 跟着目标文件走，不跟被寻址的 key 走。
//!
//! 规则只有一条：文件在全局别名目录里就落在 `~/.byk/deps/`，否则落在文件所在目录的
//! `.byk/deps/` 下，目录名由文件自己的名字决定。链接文件没有自己的依赖目录，它继承
//! 目标的——所以同一份文件从任何入口访问都只有一份 deps。

use std::path::{Path, PathBuf};

use crate::deps;
use crate::model::{PathLayout, build_file_key};
use crate::utils::path::{canonical, dir_of};

/// 一个别名文件的 deps 身份：key（目录名）、作用域与落点。
pub(crate) struct DepsIdentity {
    pub(crate) key: String,
    pub(crate) is_global: bool,
    pub(crate) dir: PathBuf,
}

/// 文件的 deps 身份；文件名取不出名字时返回 `None`。
///
/// 链接目标不一定叫 `*.byk.json`（`link` 接受任意对象文件），此时退回文件名的
/// 主段，保证它仍然只有一份 deps。
pub(crate) fn deps_identity(path: &Path, layout: &PathLayout) -> Option<DepsIdentity> {
    let name = path.file_name()?.to_str()?;
    let stem = match name.strip_suffix(".byk.json") {
        Some(stem) => stem.to_string(),
        None => Path::new(name).file_stem()?.to_str()?.to_string(),
    };
    let parent = dir_of(path);
    let is_global = canonical(Path::new(&parent)) == canonical(&layout.alias_dir);
    let key = build_file_key(&stem, is_global);
    let dir = deps::deps_dir(&key, is_global, Path::new(&parent), &layout.root_dir);
    Some(DepsIdentity {
        key,
        is_global,
        dir,
    })
}

/// 扫描期注入的 `${deps_dir}`：只对别名文件（`*.byk.json`）生效。
pub(crate) fn deps_var(path: &Path, layout: &PathLayout) -> Option<String> {
    path.file_name()?.to_str()?.strip_suffix(".byk.json")?;
    deps_identity(path, layout).map(|id| id.dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn layout() -> PathLayout {
        PathLayout {
            root_dir: PathBuf::from("/home/u/.byk"),
            alias_dir: PathBuf::from("/home/u/.byk/alias"),
        }
    }

    #[test]
    fn global_files_live_under_the_byk_root() {
        let id = deps_identity(Path::new("/home/u/.byk/alias/ops.byk.json"), &layout()).unwrap();
        assert_eq!(id.key, "global@ops");
        assert!(id.is_global);
        assert_eq!(id.dir, PathBuf::from("/home/u/.byk/deps/global@ops"));
    }

    #[test]
    fn project_files_live_beside_themselves() {
        let id = deps_identity(Path::new("/work/app/tool.byk.json"), &layout()).unwrap();
        assert_eq!(id.key, "work@tool");
        assert!(!id.is_global);
        assert_eq!(id.dir, PathBuf::from("/work/app/.byk/deps/work@tool"));
    }

    #[test]
    fn anonymous_file_keeps_an_empty_stem() {
        let id = deps_identity(Path::new("/home/u/.byk/alias/.byk.json"), &layout()).unwrap();
        assert_eq!(id.key, "global@");
        assert_eq!(id.dir, PathBuf::from("/home/u/.byk/deps/global@"));
    }

    #[test]
    fn non_alias_link_target_uses_its_file_stem() {
        let id = deps_identity(Path::new("/work/app/run.json"), &layout()).unwrap();
        assert_eq!(id.key, "work@run");
        assert_eq!(id.dir, PathBuf::from("/work/app/.byk/deps/work@run"));
    }

    #[test]
    fn deps_var_only_for_alias_files() {
        assert_eq!(
            deps_var(Path::new("/home/u/.byk/alias/ops.byk.json"), &layout()).as_deref(),
            Some("/home/u/.byk/deps/global@ops")
        );
        assert!(deps_var(Path::new("/work/app/run.json"), &layout()).is_none());
    }
}
