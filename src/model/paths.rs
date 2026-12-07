//! CLI 持久化目录布局。
//!
//! byk 自己只碰家目录（`~/.byk`）；默认域的根在 `~/.byk/alias`，其余域由
//! `byk.config.json` 的 `domains` 登记，名字与根都放在 [`Domains`] 里。

use std::path::{Path, PathBuf};

use super::config::Config;
use super::domain::{DOMAINS_KEY, Domains, parse_domains};
use super::{DEFAULT_DOMAIN, Scope};

/// CLI Home 里的设置文件；`byk.*.json` 是特殊文件的命名族。
const CONFIG_FILE: &str = "byk.config.json";

pub struct PathLayout {
    pub root_dir: PathBuf,
    config: Config,
    domains: Domains,
    /// `byk.config.json` 里被跳过的域条目；由 `print check` 负责显示。
    domain_warnings: Vec<String>,
}

impl PathLayout {
    pub fn new() -> Self {
        Self::with_name("byk")
    }

    /// 不创建任何目录：别名目录缺失时扫描结果天然为空。
    pub fn with_name(app_name: &str) -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| {
            eprintln!("无法获取用户主目录，回退到当前目录");
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        });
        let root_dir = home.join(format!(".{}", app_name));
        let alias_dir = root_dir.join("alias");
        Self::from_dirs(root_dir, alias_dir)
    }

    /// 指定根与默认域目录；测试与需要自定义布局的调用方使用。
    ///
    /// 顺手读 `<root>/byk.config.json`：缺文件是常态，读不懂交给读设置的那条路径报
    /// （`byk file config`），这里只拿它派生域名。
    pub(crate) fn from_dirs(root_dir: PathBuf, alias_dir: PathBuf) -> Self {
        let config = Config::load(&root_dir.join(CONFIG_FILE));
        let mut domains = Domains::with_default(DEFAULT_DOMAIN, alias_dir);
        let domain_warnings = load_domains(&mut domains, &config);
        Self {
            root_dir,
            config,
            domains,
            domain_warnings,
        }
    }

    /// 设置文档；`byk file config` 与下载通道都从这里取，不必各自再读一遍文件。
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

    /// `byk file config` 的目标文件：CLI Home 根部的 `byk.config.json`。
    ///
    /// 由 `root_dir` 推导而不是单独存一个字段，省得两处各写一遍、
    /// 将来改了目录却只改到一半。
    pub fn config_path(&self) -> PathBuf {
        self.root_dir.join(CONFIG_FILE)
    }

    /// `byk file tap` 管理的仓库目录：CLI Home 下的 `tap/`。
    ///
    /// 布局是 `<tap>/<user>/<repo>/`，与 `clone --tap` 扫描本地索引的两层结构一致。
    pub fn tap_dir(&self) -> PathBuf {
        self.root_dir.join("tap")
    }

    /// `byk file tap` 的账本：`tap/index.json`。
    ///
    /// 只有 `byk file tap` 读写它。放在 `tap/` 根部是安全的：扫描器按
    /// `<tap>/<user>/<repo>/byk.tap.json` 两层找索引，`index.json` 含点号，
    /// 不会被当成用户名。
    pub fn tap_index_path(&self) -> PathBuf {
        self.tap_dir().join("index.json")
    }

    /// `byk add` 的账本：CLI Home 根部的 `add.json`。
    ///
    /// 放在 alias 目录之外：那里只看 `*.byk.json`，但账本混进去早晚会被
    /// 当成一个别名文件扫到。
    pub fn add_ledger_path(&self) -> PathBuf {
        self.root_dir.join("add.json")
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
            home.join(".fcbyk_test_paths3").join("byk.config.json")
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

    #[test]
    fn the_add_ledger_sits_outside_the_alias_directory() {
        let layout = PathLayout::with_name("fcbyk_test_paths6");
        let home = dirs::home_dir().unwrap();

        assert_eq!(
            layout.add_ledger_path(),
            home.join(".fcbyk_test_paths6").join("add.json")
        );
        assert!(!layout.add_ledger_path().starts_with(layout.alias_dir()));
    }
}
