//! CLI 持久化目录布局。
//!
//! byk 自己只碰家目录（`~/.byk`）；合并空间只扫描一个别名目录，默认是
//! `~/.byk/alias/`，可用配置项 `alias.dir` 改写。配置只保存 `lang`、`net.github`、
//! `alias.dir` 等设置。

use std::path::{Path, PathBuf};

use super::config::Config;
use crate::i18n::{self, Lang, tr};

/// 配置里 alias.dir 的键路径。
pub(crate) const ALIAS_DIR_SETTING: &str = "alias.dir";

/// 旧键名，仅作读取兼容；写入一律用 `alias.dir`。
const LEGACY_ALIAS_BASE_SETTING: &str = "alias.base";

/// CLI Home 里的 `cli` 目录：byk 自身的文件落在里面。
const CLI_DIR: &str = "cli";

/// `cli` 目录下的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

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
        Self::from_root(root_dir)
    }

    /// 从 CLI 根目录构造：先读配置，再按 `alias.dir` 决定别名目录。
    fn from_root(root_dir: PathBuf) -> Self {
        let config = Config::load(&root_dir.join(CLI_DIR).join(CONFIG_FILE));
        i18n::set(Lang::from_setting(config.text("lang").as_deref()));
        let alias_dir = configured_alias_dir(&config, &root_dir);
        Self {
            root_dir,
            alias_dir,
            config,
        }
    }

    /// 指定根与别名目录；测试使用自定义根目录隔离家目录。
    ///
    /// 顺手读 `<root>/cli/byk.config.json`：缺文件是常态，读不懂交给读设置的那条路径报。
    #[cfg(test)]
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

    /// 别名目录；默认 `~/.byk/alias/`，可由 `alias.dir` 配置覆盖。
    pub fn alias_dir(&self) -> PathBuf {
        self.alias_dir.clone()
    }

    /// 设置文件：CLI Home 下 `cli/` 里的 `byk.config.json`。
    ///
    /// 由 `root_dir` 推导而不是单独存一个字段，省得两处各写一遍、
    /// 将来改了目录却只改到一半。
    pub fn config_path(&self) -> PathBuf {
        self.root_dir.join(CLI_DIR).join(CONFIG_FILE)
    }
}

/// 读取 `alias.dir`（兼容旧的 `alias.base`）；未设置或存的不是绝对路径时回落默认的 `<root>/alias`。
fn configured_alias_dir(config: &Config, root_dir: &Path) -> PathBuf {
    let raw = config
        .text(ALIAS_DIR_SETTING)
        .or_else(|| config.raw_text(LEGACY_ALIAS_BASE_SETTING));
    match raw {
        Some(raw) if Path::new(&raw).is_absolute() => PathBuf::from(raw),
        _ => root_dir.join("alias"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
    }

    #[test]
    fn alias_root_is_the_alias_directory() {
        let layout = PathLayout::with_name("fcbyk_test_paths5");
        let home = dirs::home_dir().unwrap();

        assert_eq!(
            layout.alias_dir(),
            home.join(".fcbyk_test_paths5").join("alias")
        );
    }

    #[test]
    fn alias_dir_setting_overrides_the_default_directory() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".byk");
        fs::create_dir_all(root.join("cli")).unwrap();
        let base = temp.path().join("custom-base");
        let config = serde_json::json!({ "alias": { "dir": base } });
        fs::write(
            root.join("cli").join("byk.config.json"),
            serde_json::to_string(&config).unwrap(),
        )
        .unwrap();

        let layout = PathLayout::from_root(root.clone());
        assert_eq!(layout.alias_dir(), base);

        // 旧键名仍可读，方便已有配置平滑迁移。
        let legacy = temp.path().join("legacy-base");
        let config = serde_json::json!({ "alias": { "base": legacy } });
        fs::write(
            root.join("cli").join("byk.config.json"),
            serde_json::to_string(&config).unwrap(),
        )
        .unwrap();
        let layout = PathLayout::from_root(root.clone());
        assert_eq!(layout.alias_dir(), legacy);

        // 新旧键同时存在时以新键为准。
        let config = serde_json::json!({ "alias": { "dir": base, "base": legacy } });
        fs::write(
            root.join("cli").join("byk.config.json"),
            serde_json::to_string(&config).unwrap(),
        )
        .unwrap();
        let layout = PathLayout::from_root(root.clone());
        assert_eq!(layout.alias_dir(), base);

        // 手动写入相对路径不采用，回落默认目录。
        let config = serde_json::json!({ "alias": { "dir": "./relative" } });
        fs::write(
            root.join("cli").join("byk.config.json"),
            serde_json::to_string(&config).unwrap(),
        )
        .unwrap();
        let layout = PathLayout::from_root(root.clone());
        assert_eq!(layout.alias_dir(), root.join("alias"));
    }
}
