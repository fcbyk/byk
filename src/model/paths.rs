//! CLI 持久化目录布局。
//!
//! byk 自己只碰家目录（`~/.byk`）；全局别名目录固定为 `~/.byk/alias`，项目文件在当前
//! 目录（`work` 域），两者都不能通过配置改动。

use std::path::PathBuf;

use super::Scope;
use super::config::Config;
use crate::i18n::{self, Lang, tr};

/// CLI Home 里的 `cli` 目录：byk 自身的文件落在里面。
const CLI_DIR: &str = "cli";

/// `cli` 目录下的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

/// 锁文件与设置文件同目录，命名同属 `byk.*.json` 特殊族。
const LOCK_FILE: &str = "byk.lock.json";

/// 全局别名目录名：`<root>/alias`。
const ALIAS_DIR: &str = "alias";

pub struct PathLayout {
    pub root_dir: PathBuf,
    config: Config,
    alias_dir: PathBuf,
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
        let alias_dir = root_dir.join(ALIAS_DIR);
        Self::from_dirs(root_dir, alias_dir)
    }

    /// 指定根与别名目录；测试与需要自定义布局的调用方使用。
    ///
    /// 顺手读 `<root>/cli/byk.config.json`：缺文件是常态，读不懂交给读设置的那条路径报
    /// （`byk .config`）。
    pub(crate) fn from_dirs(root_dir: PathBuf, alias_dir: PathBuf) -> Self {
        let config = Config::load(&root_dir.join(CLI_DIR).join(CONFIG_FILE));
        // 语言先定，后面拼出来的提示才是对的语言。
        i18n::set(Lang::from_setting(config.text("lang").as_deref()));
        Self {
            root_dir,
            config,
            alias_dir,
        }
    }

    /// 设置文档；`byk .config` 与下载通道都从这里取，不必各自再读一遍文件。
    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    /// 全局别名目录（`alias` 域的根）。
    pub fn alias_dir(&self) -> PathBuf {
        self.alias_dir.clone()
    }

    pub(crate) fn default_scope(&self) -> Scope {
        Scope::Alias
    }

    /// 某个域对应的根目录；`work` 取当前目录。
    pub(crate) fn root_of(&self, scope: &Scope) -> Option<PathBuf> {
        match scope {
            Scope::Work => std::env::current_dir().ok(),
            Scope::Alias => Some(self.alias_dir.clone()),
        }
    }

    /// `byk .config` 的目标文件：CLI Home 下 `cli/` 里的 `byk.config.json`。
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
    fn alias_domain_root_is_the_alias_directory() {
        let layout = PathLayout::with_name("fcbyk_test_paths5");
        let home = dirs::home_dir().unwrap();

        assert_eq!(
            layout.root_of(&Scope::Alias),
            Some(home.join(".fcbyk_test_paths5").join("alias"))
        );
        assert_eq!(layout.default_scope(), Scope::Alias);
    }
}
