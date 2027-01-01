//! CLI 持久化目录布局。
//!
//! 根目录默认 `~/.fcbyk`，可用环境变量 `FCBYK_HOME` 覆盖；全局别名目录固定为
//! `<root>/alias`，CLI 自己的文件放在 `<alias>/.cli/`，项目文件在当前目录（`work` 域），
//! 目录都不能通过配置改动。

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use super::Scope;
use super::config::Config;
use crate::i18n::{self, Lang, tr, trf};

/// 覆盖 CLI 根目录的环境变量。
const HOME_ENV: &str = "FCBYK_HOME";

/// 默认根目录名：`~/.fcbyk`。
const DEFAULT_APP_NAME: &str = "fcbyk";

/// `alias` 目录下的隐藏目录：byk 自身的文件落在里面。
const CLI_DIR: &str = ".cli";

/// `.cli` 目录下的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

/// 锁文件与设置文件同目录，命名同属 `byk.*.json` 特殊族。
const LOCK_FILE: &str = "byk.lock.json";

/// 全局别名目录名：`<root>/alias`。
const ALIAS_DIR: &str = "alias";

pub struct PathLayout {
    pub root_dir: PathBuf,
    config: Config,
    alias_dir: PathBuf,
    home_from_env: bool,
}

impl PathLayout {
    /// 生产入口：先看 `FCBYK_HOME`，未设置或为空时用 `~/.fcbyk`。
    pub fn new() -> Result<Self, String> {
        // 配置还没读，先按 locale 定语言，出错文案才有对的语言。
        i18n::set(Lang::from_setting(None));
        match env_home() {
            Some(raw) => {
                let home = dirs::home_dir();
                let root_dir = resolve_env_home(&raw, home.as_deref())?;
                Ok(Self::build(root_dir, true))
            }
            None => Ok(Self::with_name(DEFAULT_APP_NAME)),
        }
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
            env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        });
        let root_dir = home.join(format!(".{}", app_name));
        Self::build(root_dir, false)
    }

    /// 指定根与别名目录；测试与需要自定义布局的调用方使用。
    ///
    /// 顺手读 `<alias>/.cli/byk.config.json`：缺文件是常态，读不懂交给读设置的那条路径报
    /// （`byk .config`）。
    #[cfg(test)]
    pub(crate) fn from_dirs(root_dir: PathBuf, alias_dir: PathBuf) -> Self {
        Self::assemble(root_dir, alias_dir, false)
    }

    fn build(root_dir: PathBuf, home_from_env: bool) -> Self {
        let alias_dir = root_dir.join(ALIAS_DIR);
        Self::assemble(root_dir, alias_dir, home_from_env)
    }

    fn assemble(root_dir: PathBuf, alias_dir: PathBuf, home_from_env: bool) -> Self {
        let config = Config::load(&alias_dir.join(CLI_DIR).join(CONFIG_FILE));
        // 语言先定，后面拼出来的提示才是对的语言。
        i18n::set(Lang::from_setting(config.text("lang").as_deref()));
        Self {
            root_dir,
            config,
            alias_dir,
            home_from_env,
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

    /// 根目录是否来自 `FCBYK_HOME` 环境变量。
    pub(crate) fn home_from_env(&self) -> bool {
        self.home_from_env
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

    /// `byk .config` 的目标文件：`<alias>/.cli/byk.config.json`。
    ///
    /// 由 `alias_dir` 推导而不是单独存一个字段，省得两处各写一遍、
    /// 将来改了目录却只改到一半。
    pub fn config_path(&self) -> PathBuf {
        self.alias_dir.join(CLI_DIR).join(CONFIG_FILE)
    }

    /// 完整性锁文件：`<alias>/.cli/byk.lock.json`。
    pub fn lock_path(&self) -> PathBuf {
        self.alias_dir.join(CLI_DIR).join(LOCK_FILE)
    }
}

/// `FCBYK_HOME` 的值；未设置或只有空白都算未设置。
fn env_home() -> Option<OsString> {
    non_empty_env(env::var_os(HOME_ENV))
}

fn non_empty_env(raw: Option<OsString>) -> Option<OsString> {
    raw.filter(|value| !value.to_string_lossy().trim().is_empty())
}

/// 解析并校验 `FCBYK_HOME`：支持开头的 `~`，要求绝对路径，已存在时必须是目录。
///
/// 目录不存在不算错——首次写入时会按需创建，读取则表现为空 home。
fn resolve_env_home(raw: &OsString, home: Option<&Path>) -> Result<PathBuf, String> {
    let path = match raw.to_str() {
        Some(text) => {
            let text = text.trim();
            if text == "~" {
                home.ok_or_else(tilde_without_home)?.to_path_buf()
            } else if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\"))
            {
                home.ok_or_else(tilde_without_home)?.join(rest)
            } else {
                PathBuf::from(text)
            }
        }
        None => PathBuf::from(raw),
    };

    if !path.is_absolute() {
        return Err(trf!(
            "FCBYK_HOME must be an absolute path: {}",
            "FCBYK_HOME 必须是绝对路径：{}",
            path.display()
        ));
    }

    match fs::metadata(&path) {
        Ok(metadata) if !metadata.is_dir() => Err(trf!(
            "FCBYK_HOME is not a directory: {}",
            "FCBYK_HOME 不是目录：{}",
            path.display()
        )),
        _ => Ok(path),
    }
}

fn tilde_without_home() -> String {
    trf!(
        "Cannot expand ~ in FCBYK_HOME: home directory not found",
        "无法展开 FCBYK_HOME 中的 ~：找不到主目录"
    )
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
        assert!(!layout.home_from_env());
    }

    #[test]
    fn path_layout_creates_no_directories() {
        let layout = PathLayout::with_name("fcbyk_test_paths2");

        assert!(!layout.root_dir.exists());
        assert!(!layout.alias_dir().exists());
        assert!(!layout.config_path().exists());
    }

    #[test]
    fn config_sits_in_the_alias_cli_directory() {
        let layout = PathLayout::with_name("fcbyk_test_paths3");
        let home = dirs::home_dir().unwrap();
        let cli = home.join(".fcbyk_test_paths3").join("alias").join(".cli");

        assert_eq!(layout.config_path(), cli.join("byk.config.json"));
        assert_eq!(layout.lock_path(), cli.join("byk.lock.json"));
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

    #[test]
    fn blank_home_env_counts_as_unset() {
        assert!(non_empty_env(None).is_none());
        assert!(non_empty_env(Some(OsString::from(""))).is_none());
        assert!(non_empty_env(Some(OsString::from("   \t"))).is_none());
        assert_eq!(
            non_empty_env(Some(OsString::from(" /tmp/fcbyk "))),
            Some(OsString::from(" /tmp/fcbyk "))
        );
    }

    #[test]
    fn absolute_nonexistent_home_is_accepted_without_creating_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("not-yet");
        let resolved = resolve_env_home(&OsString::from(root.as_os_str()), None).unwrap();

        assert_eq!(resolved, root);
        assert!(!root.exists());
    }

    #[test]
    fn existing_directory_is_accepted() {
        let temp = tempfile::tempdir().unwrap();
        let resolved = resolve_env_home(&OsString::from(temp.path().as_os_str()), None).unwrap();

        assert_eq!(resolved, temp.path());
    }

    #[test]
    fn relative_home_is_rejected() {
        let error = resolve_env_home(&OsString::from("relative/fcbyk"), None).unwrap_err();
        assert!(error.contains("must be an absolute path"), "{error}");
        assert!(error.contains("relative/fcbyk"), "{error}");
    }

    #[test]
    fn existing_file_is_rejected_as_not_a_directory() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("home.txt");
        fs::write(&file, "x").unwrap();

        let error = resolve_env_home(&OsString::from(file.as_os_str()), None).unwrap_err();
        assert!(error.contains("not a directory"), "{error}");
    }

    #[test]
    fn tilde_expands_against_the_home_directory() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let resolved = resolve_env_home(&OsString::from("~/fcbyk-home"), Some(home)).unwrap();
        assert_eq!(resolved, home.join("fcbyk-home"));

        let resolved = resolve_env_home(&OsString::from("~"), Some(home)).unwrap();
        assert_eq!(resolved, home);

        let error = resolve_env_home(&OsString::from("~/x"), None).unwrap_err();
        assert!(error.contains("Cannot expand ~"), "{error}");
    }

    #[test]
    fn from_dirs_reads_config_from_the_alias_cli_directory() {
        let temp = tempfile::tempdir().unwrap();
        let alias = temp.path().join("alias");
        let cli = alias.join(".cli");
        fs::create_dir_all(&cli).unwrap();
        fs::write(cli.join("byk.config.json"), r#"{"lang":"zh"}"#).unwrap();

        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), alias);
        assert_eq!(layout.config().text("lang").as_deref(), Some("zh"));
        assert_eq!(layout.config_path(), cli.join("byk.config.json"));
        assert_eq!(layout.lock_path(), cli.join("byk.lock.json"));
    }
}
