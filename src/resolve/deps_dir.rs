//! 别名文件的依赖目录：deps 跟着文件走，不跟被寻址的 key 走。
//!
//! 规则只有一条：依赖落在文件所在目录的 `.byk_deps/<stem>/` 下，匿名文件（`.byk.json`）
//! 用 `@`。链接文件没有自己的依赖目录，它继承目标的——所以同一份文件从任何入口访问
//! 都只有一份 deps。

use std::path::{Path, PathBuf};

use crate::deps;
use crate::utils::path::dir_of;

/// 一个别名文件的 deps 身份：目录名与落点。
pub(crate) struct DepsIdentity {
    pub(crate) key: String,
    pub(crate) dir: PathBuf,
}

/// 文件的 deps 身份；不是 `*.byk.json` 时返回 `None`。
pub(crate) fn deps_identity(path: &Path) -> Option<DepsIdentity> {
    let stem = path.file_name()?.to_str()?.strip_suffix(".byk.json")?;
    let key = if stem.is_empty() {
        "@".to_string()
    } else {
        stem.to_string()
    };
    let dir = deps::deps_dir(Path::new(&dir_of(path)), &key);
    Some(DepsIdentity { key, dir })
}

/// 扫描期注入的 `${deps_dir}`：只对别名文件（`*.byk.json`）生效。
pub(crate) fn deps_var(path: &Path) -> Option<String> {
    deps_identity(path).map(|id| id.dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_files_live_beside_themselves() {
        let id = deps_identity(Path::new("/work/app/tool.byk.json")).unwrap();
        assert_eq!(id.key, "tool");
        assert_eq!(id.dir, Path::new("/work/app/.byk_deps/tool"));
    }

    #[test]
    fn alias_files_live_beside_the_alias_file() {
        let id = deps_identity(Path::new("/home/u/.byk/alias/ops.byk.json")).unwrap();
        assert_eq!(id.key, "ops");
        assert_eq!(id.dir, Path::new("/home/u/.byk/alias/.byk_deps/ops"));
    }

    #[test]
    fn anonymous_file_uses_at() {
        let id = deps_identity(Path::new("/home/u/.byk/alias/.byk.json")).unwrap();
        assert_eq!(id.key, "@");
        assert_eq!(id.dir, Path::new("/home/u/.byk/alias/.byk_deps/@"));
    }

    #[test]
    fn non_alias_files_have_no_identity() {
        assert!(deps_identity(Path::new("/work/app/run.json")).is_none());
        assert!(deps_var(Path::new("/work/app/run.json")).is_none());
    }

    #[test]
    fn deps_var_is_the_identity_dir() {
        let want = Path::new("/home/u/.byk/alias")
            .join(".byk_deps")
            .join("ops");
        let want = want.to_string_lossy();

        assert_eq!(
            deps_var(Path::new("/home/u/.byk/alias/ops.byk.json")).as_deref(),
            Some(want.as_ref())
        );
    }
}
