//! 依赖目录的布局与名称。

use std::path::{Path, PathBuf};

/// 依赖目录的容器：与别名文件同级的隐藏目录，叶子是文件自己的名字。
pub(crate) const DEPS_ROOT: &str = ".byk_deps";

/// 容器里的自忽略文件：装依赖时放一个，卸载到空时连同容器一起收掉。
pub(crate) const GITIGNORE: &str = ".gitignore";

/// 某个别名文件的依赖目录：`<文件所在目录>/.byk_deps/<key>`。
///
/// `key` 是文件自己的 stem（匿名文件是 `@`），由 `resolve::deps_identity` 决定——
/// 同一份文件从任何入口访问都只有一份依赖。
pub(crate) fn deps_dir(file_dir: &Path, key: &str) -> PathBuf {
    file_dir.join(DEPS_ROOT).join(key)
}

/// pip 虚拟环境在专属目录里的目录名（隐藏目录，避开文件同步的落点空间）。
pub(crate) const VENV_DIR: &str = ".venv";

/// npm 包装进专属目录下的 `node_modules`（无需虚拟环境：node_modules 本身就是目录级隔离）。
pub(crate) const NODE_MODULES: &str = "node_modules";

/// venv 里可执行文件所在子目录：Unix 是 `bin`，Windows 是 `Scripts`。
pub(crate) fn venv_bin_dir() -> &'static str {
    #[cfg(windows)]
    {
        "Scripts"
    }
    #[cfg(not(windows))]
    {
        "bin"
    }
}

/// venv 的 `bin`（/`Scripts`）目录，用于前置到 PATH。
pub(crate) fn venv_bin(deps_dir: &Path) -> PathBuf {
    deps_dir.join(VENV_DIR).join(venv_bin_dir())
}

/// 专属目录下 npm 可执行脚本所在目录（node_modules/.bin），全平台同名。
pub(crate) fn node_modules_bin(deps_dir: &Path) -> PathBuf {
    deps_dir.join(NODE_MODULES).join(".bin")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deps_dir_sits_beside_the_file() {
        let project = Path::new("/work/app");

        assert_eq!(
            deps_dir(project, "ops"),
            project.join(".byk_deps").join("ops")
        );
        // 匿名文件：key 就是 `@`
        assert_eq!(deps_dir(project, "@"), project.join(".byk_deps").join("@"));
        // 默认域文件在 `~/.byk/alias/` 下，规则相同
        assert_eq!(
            deps_dir(Path::new("/home/u/.byk/alias"), "ops"),
            Path::new("/home/u/.byk/alias")
                .join(".byk_deps")
                .join("ops")
        );
    }
}
