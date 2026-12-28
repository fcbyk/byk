//! CLI 持久化目录布局。
//!
//! byk 自己只碰家目录（`~/.byk`）；全局别名目录固定在 `~/.byk/alias/`，与当前目录
//! （`work`）一起构成仅有的两个域。配置只保存 `lang`、`net.github` 等设置。

use std::path::PathBuf;

use super::config::Config;
use super::scope::Scope;
use crate::i18n::{self, Lang, tr};

/// CLI Home 里的 `cli` 目录：byk 自身的文件落在里面。
const CLI_DIR: &str = "cli";

/// `cli` 目录下的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

/// 锁文件与设置文件同目录，命名同属 `byk.*.json` 特殊族。
const LOCK_FILE: &str = "byk.lock.json";

pub struct PathLayout {
    pub root_dir: PathBuf,
    alias_dir: PathBuf,
    config: Config,
}

impl PathLayout {
    pub fn new() -> Self {
        Self::with_name("byk")
    }

    /// 不创建任何目录：别名目录缺失时扫描结果天然为空。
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
        let alias_dir = root_dir.join("alias");
        Self::from_dirs(root_dir, alias_dir)
    }

    /// 指定根与别名目录；测试使用自定义根目录隔离家目录。
    ///
    /// 顺手读 `<root>/cli/byk.config.json`：缺文件是常态，读不懂交给读设置的那条路径报。
    pub(crate) fn from_dirs(root_dir: PathBuf, alias_dir: PathBuf) -> Self {
        let config = Config::load(&root_dir.join(CLI_DIR).join(CONFIG_FILE));
        i18n::set(Lang::from_setting(config.text("lang").as_deref()));
        Self {
            root_dir,
            alias_dir,
            config,
        }
    }

    /// 设置文档；对象模式的设置函数与下载通道都从这里取，不必各自再读一遍文件。
    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    /// 全局别名目录 `~/.byk/alias/`。
    pub fn alias_dir(&self) -> PathBuf {
        self.alias_dir.clone()
    }

    /// 域对应的根目录；`work` 取当前目录，`alias` 固定为全局别名目录。
    pub(crate) fn root_of(&self, scope: &Scope) -> Option<PathBuf> {
        match scope {
            Scope::Work => std::env::current_dir().ok(),
            Scope::Alias => Some(self.alias_dir()),
        }
    }

    /// 设置文件：CLI Home 下 `cli/` 里的 `byk.config.json`。
    ///
    /// 由 `root_dir` 推导而不是单独存一个字段，省得两处各写一遍、
    /// 将来改了目录却只改到一半。
    pub fn config_path(&self) -> PathBuf {
        self.root_dir.join(CLI_DIR).join(CONFIG_FILE)
    }

    /// 完整性锁文件：`~/.byk/cli/byk.lock.json`。
    pub fn lock_path(&self) -> PathBuf {
        self.root_dir.join(CLI_DIR).join(LOCK_FILE)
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
        assert_eq!(
            layout.alias_dir(),
            home.join(".fcbyk_test_paths").join("alias")
        );
    }

    #[test]
    fn path_layout_creates_no_directories() {
        let layout = PathLayout::with_name("fcbyk_test_paths2");

        assert!(!layout.root_dir.exists());
        assert!(!layout.alias_dir().exists());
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
        assert_eq!(
            layout.lock_path(),
            home.join(".fcbyk_test_paths3")
                .join("cli")
                .join("byk.lock.json")
        );
    }

    #[test]
    fn alias_root_is_the_alias_directory() {
        let layout = PathLayout::with_name("fcbyk_test_paths5");
        let home = dirs::home_dir().unwrap();

        assert_eq!(
            layout.alias_dir(),
            home.join(".fcbyk_test_paths5").join("alias")
        );
        assert_eq!(
            layout.root_of(&Scope::Alias),
            Some(home.join(".fcbyk_test_paths5").join("alias"))
        );
        assert!(layout.root_of(&Scope::Work).is_some());
    }
}
