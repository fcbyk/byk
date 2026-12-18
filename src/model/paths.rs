//! CLI 持久化目录布局。
//!
//! byk 自己只碰家目录（`~/.byk`）；默认域的根在 `~/.byk/alias`，其余域由
//! `~/.byk/cli/byk.config.json` 的 `domains` 登记，名字与根都放在 [`Domains`] 里。

use std::path::{Path, PathBuf};

use super::config::Config;
use super::domain::{DOMAINS_KEY, Domains, parse_domains};
use super::{DEFAULT_DOMAIN, Scope};
use crate::i18n::{self, Lang, tr};

/// CLI Home 里的 `cli` 目录：byk 自身的文件落在里面。
const CLI_DIR: &str = "cli";

/// 别名文件后缀：只认 `.byk.yml`，`.byk.yaml` 不是别名文件。
pub(crate) const ALIAS_SUFFIX: &str = ".byk.yml";

/// 文件名是否以别名后缀结尾，返回去掉后缀的 stem。
pub(crate) fn alias_stem(name: &str) -> Option<&str> {
    name.strip_suffix(ALIAS_SUFFIX)
}

/// `<stem>.byk.yml`；空 stem 得到匿名文件名 `.byk.yml`。
pub(crate) fn alias_file_name(stem: &str) -> String {
    format!("{stem}{ALIAS_SUFFIX}")
}

/// `cli` 目录下的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

/// 锁文件与设置文件同目录，命名同属 `byk.*.json` 特殊族。
const LOCK_FILE: &str = "byk.lock.json";

pub struct PathLayout {
    pub root_dir: PathBuf,
    config: Config,
    domains: Domains,
    /// `byk.config.json` 里被跳过的域条目；由 `check` 负责显示。
    domain_warnings: Vec<String>,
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

    /// 指定根与默认域目录；测试与需要自定义布局的调用方使用。
    ///
    /// 顺手读 `<root>/cli/byk.config.json`：缺文件是常态，读不懂交给读设置的那条路径报
    /// （`byk -c config`），这里只拿它派生域名。
    pub(crate) fn from_dirs(root_dir: PathBuf, alias_dir: PathBuf) -> Self {
        let config = Config::load(&root_dir.join(CLI_DIR).join(CONFIG_FILE));
        // 语言先定，后面域解析拼出来的警告才是对的语言。
        i18n::set(Lang::from_setting(config.text("lang").as_deref()));
        let mut domains = Domains::with_default(DEFAULT_DOMAIN, alias_dir);
        let domain_warnings = load_domains(&mut domains, &config);
        Self {
            root_dir,
            config,
            domains,
            domain_warnings,
        }
    }

    /// 设置文档；`byk -c config` 与下载通道都从这里取，不必各自再读一遍文件。
    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    /// `byk.config.json` 里被跳过的域条目。
    pub(crate) fn domain_warnings(&self) -> &[String] {
        &self.domain_warnings
    }

    pub(crate) fn domains(&self) -> &Domains {
        &self.domains
    }

    /// 测试专用：往注册表里插域，验证多域下的解析。
    #[cfg(test)]
    pub(crate) fn domains_mut(&mut self) -> &mut Domains {
        &mut self.domains
    }

    /// 默认域（CLI 别名目录）。
    pub fn alias_dir(&self) -> PathBuf {
        self.domains
            .root(DEFAULT_DOMAIN)
            .unwrap_or(Path::new(""))
            .to_path_buf()
    }

    pub(crate) fn default_scope(&self) -> Scope {
        self.domains.default_scope()
    }

    /// 某个域对应的根目录；`work` 取当前目录。
    pub(crate) fn root_of(&self, scope: &Scope) -> Option<PathBuf> {
        match scope {
            Scope::Work => std::env::current_dir().ok(),
            Scope::Named(name) => self.domains.root(name).map(Path::to_path_buf),
        }
    }

    /// `byk -c config` 的目标文件：CLI Home 下 `cli/` 里的 `byk.config.json`。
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

/// 把 `byk.config.json` 的 `domains` 灌进注册表，返回被跳过条目的警告。
fn load_domains(domains: &mut Domains, config: &Config) -> Vec<String> {
    let (specs, warnings) = parse_domains(config.raw().get(DOMAINS_KEY));
    for spec in specs {
        // 同名（`alias`）覆盖 `with_default` 建的那条：这正是「把默认域指到别处」
        domains.insert(&spec.name, spec.root, spec.merge);
    }
    warnings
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
    fn default_domain_root_is_the_alias_directory() {
        let layout = PathLayout::with_name("fcbyk_test_paths5");
        let home = dirs::home_dir().unwrap();

        assert_eq!(
            layout.domains().root(DEFAULT_DOMAIN),
            Some(home.join(".fcbyk_test_paths5").join("alias").as_path())
        );
        assert_eq!(
            layout.default_scope(),
            Scope::Named(DEFAULT_DOMAIN.to_string())
        );
    }
}
