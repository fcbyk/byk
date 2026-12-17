//! 别名文件的依赖目录布局与从它派生的内置变量值。
//!
//! 只是地址约定：不创建目录、不记录清单、不安装依赖；目录名只由文件位置决定。

use std::path::{Path, PathBuf};

use crate::utils::path::dir_of;
use crate::utils::quote::quote;

/// 依赖容器：与别名文件同级的隐藏目录，叶子是文件自己的名字。
const DEPS_ROOT: &str = ".byk_deps";

/// venv 在专属目录里的目录名；`deps_pip_bin` 与 `py_venv_init` 共用它。
const VENV_DIR: &str = ".venv";

const NODE_MODULES: &str = "node_modules";

/// 别名文件的 stem：`tool.byk.json` → `tool`；匿名 `.byk.json` → `@`；非 `.byk.json` 无 stem。
pub(crate) fn file_stem(path: &Path) -> Option<String> {
    let stem = path.file_name()?.to_str()?.strip_suffix(".byk.json")?;
    Some(if stem.is_empty() {
        "@".to_string()
    } else {
        stem.to_string()
    })
}

/// `<文件所在目录>/.byk_deps/<stem>`；匿名 `.byk.json` 的叶子是 `@`。
pub(crate) fn deps_dir(path: &Path) -> Option<PathBuf> {
    let key = file_stem(path)?;
    Some(PathBuf::from(dir_of(path)).join(DEPS_ROOT).join(key))
}

/// 建 venv 用的系统解释器：Unix 是 `python3`，Windows 是 `python`。
pub(crate) fn python_command() -> &'static str {
    #[cfg(windows)]
    {
        "python"
    }
    #[cfg(not(windows))]
    {
        "python3"
    }
}

fn venv_dir(deps_dir: &Path) -> PathBuf {
    deps_dir.join(VENV_DIR)
}

fn venv_bin_dir() -> &'static str {
    #[cfg(windows)]
    {
        "Scripts"
    }
    #[cfg(not(windows))]
    {
        "bin"
    }
}

/// venv 的 `bin`（Windows 是 `Scripts`）目录。
pub(crate) fn pip_bin(deps_dir: &Path) -> PathBuf {
    venv_dir(deps_dir).join(venv_bin_dir())
}

/// 专属目录下 npm 可执行脚本所在目录；全平台同名。
pub(crate) fn npm_bin(deps_dir: &Path) -> PathBuf {
    deps_dir.join(NODE_MODULES).join(".bin")
}

/// 建 venv 的成品命令；venv 路径按目标 shell 的引号规则包好。
pub(crate) fn venv_init(deps_dir: &Path) -> String {
    format!(
        "{} -m venv {}",
        python_command(),
        quote(&venv_dir(deps_dir).to_string_lossy())
    )
}

/// `.byk_deps` 容器里的 `.gitignore`；内容恒为 `*`，整个依赖目录都不进版本库。
fn deps_gitignore(deps_dir: &Path) -> PathBuf {
    deps_dir.parent().unwrap_or(deps_dir).join(".gitignore")
}

/// 初始化专属依赖目录的成品命令：建目录 + 在 `.byk_deps` 容器写 `.gitignore`（`*`）。
///
/// 幂等：目录已存在时静默跳过；`.gitignore` 每次都覆盖写同一个 `*`。
pub(crate) fn init_deps(deps_dir: &Path) -> String {
    #[cfg(windows)]
    {
        // cmd 的 `if` 作用域会吞掉整条 `&` 链，括号把条件收住，后面的 `echo` 才不受目录存在与否影响。
        format!(
            "(if not exist {dir} mkdir {dir}) & echo *> {gitignore}",
            dir = quote(&deps_dir.to_string_lossy()),
            gitignore = quote(&deps_gitignore(deps_dir).to_string_lossy())
        )
    }
    #[cfg(not(windows))]
    {
        format!(
            "mkdir -p {} && printf '*\\n' > {}",
            quote(&deps_dir.to_string_lossy()),
            quote(&deps_gitignore(deps_dir).to_string_lossy())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_stem_derives_from_file_name() {
        assert_eq!(
            file_stem(Path::new("/work/app/tool.byk.json")),
            Some("tool".to_string())
        );
        assert_eq!(
            file_stem(Path::new("/home/u/.byk/alias/ops.byk.json")),
            Some("ops".to_string())
        );
        assert_eq!(
            file_stem(Path::new("/home/u/.byk/alias/.byk.json")),
            Some("@".to_string())
        );
        assert_eq!(file_stem(Path::new("/work/app/run.json")), None);
    }

    #[test]
    fn files_live_beside_themselves() {
        assert_eq!(
            deps_dir(Path::new("/work/app/tool.byk.json")),
            Some(Path::new("/work/app/.byk_deps/tool").to_path_buf())
        );
        assert_eq!(
            deps_dir(Path::new("/home/u/.byk/alias/ops.byk.json")),
            Some(Path::new("/home/u/.byk/alias/.byk_deps/ops").to_path_buf())
        );
        assert_eq!(
            deps_dir(Path::new("/home/u/.byk/alias/.byk.json")),
            Some(Path::new("/home/u/.byk/alias/.byk_deps/@").to_path_buf())
        );
        assert_eq!(deps_dir(Path::new("/work/app/run.json")), None);
    }

    #[test]
    fn bin_and_init_share_the_venv_path() {
        let deps = Path::new("/work/app/.byk_deps/tool");
        let bin = if cfg!(windows) { "Scripts" } else { "bin" };

        assert_eq!(pip_bin(deps), deps.join(".venv").join(bin));
        assert_eq!(npm_bin(deps), deps.join("node_modules").join(".bin"));

        let python = if cfg!(windows) { "python" } else { "python3" };
        let venv = deps.join(".venv").to_string_lossy().into_owned();
        assert_eq!(
            venv_init(deps),
            format!("{python} -m venv {}", quote(&venv))
        );
    }

    #[test]
    fn init_is_a_platform_command() {
        let deps = Path::new("/work/app/.byk_deps/tool");
        let gitignore = deps
            .parent()
            .unwrap()
            .join(".gitignore")
            .to_string_lossy()
            .into_owned();

        if cfg!(windows) {
            assert_eq!(
                init_deps(deps),
                format!(
                    "(if not exist {} mkdir {}) & echo *> {}",
                    quote(&deps.to_string_lossy()),
                    quote(&deps.to_string_lossy()),
                    quote(&gitignore)
                )
            );
        } else {
            assert_eq!(
                init_deps(deps),
                format!(
                    "mkdir -p {} && printf '*\\n' > {}",
                    quote(&deps.to_string_lossy()),
                    quote(&gitignore)
                )
            );
        }
    }
}
