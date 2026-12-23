//! CLI 持久化目录布局。
//!
//! byk 自己只碰家目录（`~/.byk`）：设置文件落在 `~/.byk/cli/byk.config.json`。
//! 别名文件只扫当前目录，没有全局别名目录。

use std::path::{Path, PathBuf};

use super::config::Config;
use crate::i18n::{self, Lang, tr};

/// CLI Home 里的 `cli` 目录：byk 自身的文件落在里面。
const CLI_DIR: &str = "cli";

/// `cli` 目录下的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

pub struct PathLayout {
    pub root_dir: PathBuf,
    work_dir: PathBuf,
}

impl PathLayout {
    pub fn new() -> Self {
        Self::with_name("byk")
    }

    /// 不创建任何目录：当前目录没有别名文件时扫描结果天然为空。
    pub fn with_name(app_name: &str) -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| {
            eprintln!(
                "{}",
                tr!(
                    "Failed to locate the home directory; falling back to the current directory",
                    "无法获取用户主目录，回退到当前目录"
                )
            );
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        });
        let root_dir = home.join(format!(".{}", app_name));
        let work_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self::from_dirs(root_dir, work_dir)
    }

    /// 指定 CLI 根与工作目录；测试与需要自定义布局的调用方使用。
    ///
    /// 顺手读 `<root>/cli/byk.config.json` 定界面语言；缺文件是常态，读不懂交给读设置的那条路径报
    /// （`byk -c config`）。
    pub(crate) fn from_dirs(root_dir: PathBuf, work_dir: PathBuf) -> Self {
        let config = Config::load(&root_dir.join(CLI_DIR).join(CONFIG_FILE));
        // 语言先定，后面文案才是对的语言。
        i18n::set(Lang::from_setting(config.text("lang").as_deref()));
        Self { root_dir, work_dir }
    }

    /// 调用 byk 时的工作目录：扫描与文件地址都以它为根。
    pub(crate) fn work_dir(&self) -> &Path {
        &self.work_dir
    }

    /// `byk -c config` 的目标文件：CLI Home 下 `cli/` 里的 `byk.config.json`。
    ///
    /// 由 `root_dir` 推导而不是单独存一个字段，省得两处各写一遍、
    /// 将来改了目录却只改到一半。
    pub fn config_path(&self) -> PathBuf {
        self.root_dir.join(CLI_DIR).join(CONFIG_FILE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_layout_with_name_structure() {
        let layout = PathLayout::with_name("fcbyk_test_paths");
        let home = dirs::home_dir().unwrap();

        assert_eq!(layout.root_dir, home.join(".fcbyk_test_paths"));
        assert_eq!(layout.work_dir(), std::env::current_dir().unwrap());
    }

    #[test]
    fn path_layout_creates_no_directories() {
        let layout = PathLayout::with_name("fcbyk_test_paths2");

        assert!(!layout.root_dir.exists());
        assert!(!layout.config_path().exists());
    }

    #[test]
    fn config_sits_in_the_cli_home() {
        let layout = PathLayout::with_name("fcbyk_test_paths3");
        let home = dirs::home_dir().unwrap();

        assert_eq!(
            layout.config_path(),
            home.join(".fcbyk_test_paths3")
                .join("cli")
                .join("byk.config.json")
        );
    }
}
