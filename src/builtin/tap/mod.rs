//! `byk -c tap`：把 tap 仓库装进 `~/.byk/tap/`，装的就是那个目录本身。
//!
//! 没有账本：`tap/<user>/byk-<repo>` 在就是装了，删掉就是没装，所以 `list` /
//! `update` / `remove` 全走扫盘，`add` 只是克隆出这个目录。安装时的 ref 记在
//! checkout 自己的 `.git/config`（`byk.ref`），来源地址本来就在
//! `remote.origin.url`——更新与显示都从仓库里读，同 Homebrew。

mod fetch;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use colored::Colorize;

use crate::output::help::{
    VerbInfo, help_flag_candidates, help_options, render_verb_page, requested_verb_help,
    verb_candidates,
};
use crate::output::table;

use crate::model::PathLayout;
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;

/// 已注册的动词；顺序即帮助与错误提示顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "list",
        description: "Show every installed repository",
        usage: "",
    },
    VerbInfo {
        name: "add",
        description: "Install a repository, optionally from any git URL",
        usage: "<user>/<repo>[@<ref>] [<git-url>]",
    },
    VerbInfo {
        name: "update",
        description: "Pull the latest commits from upstream",
        usage: "[<user>/<repo>]",
    },
    VerbInfo {
        name: "remove",
        description: "Delete an installed repository",
        usage: "<user>/<repo>",
    },
];

const BASE: &str = "byk -c tap";

const USAGE: &str = "byk -c tap [OPTIONS] [COMMAND] [ARGS]...";

/// 没写来源地址时的默认源，也是 `github.com` 在 `list` 里的写法。
const ORIGIN: &str = "github";

/// tap 仓库在 GitHub 上与本地目录里统一带前缀：`user/hello` 对应 `user/byk-hello`。
///
/// 前缀只在拼 GitHub 地址与目录名时加，用户写的名字原样当逻辑名字——不同 Homebrew
/// 的 `homebrew-`，这里不做回读：`user/byk-hello` 指的就是 `user/byk-byk-hello`。
const REPO_PREFIX: &str = "byk-";

/// 逻辑名字 → GitHub 仓库名 / 目录名。
pub(crate) fn with_prefix(name: &str) -> String {
    format!("{REPO_PREFIX}{name}")
}

/// 目录名 → 逻辑名字：去掉一次前缀；没有前缀的目录不是 byk 放的，返回 `None`。
///
/// 只用于读盘——用户写的名字永远不经过这里，所以 `user/byk-hello` 不会被读回
/// `user/hello`。
pub(crate) fn logical_name(dir_name: &str) -> Option<&str> {
    dir_name
        .strip_prefix(REPO_PREFIX)
        .filter(|rest| !rest.is_empty())
}

/// 仓库目录：`<tap>/<user>/byk-<repo>`。
///
/// 目录带前缀、逻辑名字不带，所以 `add` 与 `clone --tap` 必须走同一个函数，
/// 两边拼错一格就找不到对方的仓库。
pub(super) fn dir_of(tap_dir: &Path, user: &str, repo: &str) -> PathBuf {
    tap_dir.join(user).join(with_prefix(repo))
}

/// 默认 ref，与 `clone --tap` 一致；checkout 里没有 `byk.ref` 就是它。
const DEFAULT_REF: &str = "HEAD";

/// 仓库根的索引文件；`add` 校验它，`list` 用它判断这份 checkout 能不能被 `--tap` 用。
const INDEX_FILE: &str = "byk.tap.json";

/// 没有 host 的来源（`file://`、本地路径）在 `list` 里的记法。
const LOCAL_ORIGIN: &str = "local";

/// 默认 tap 仓库的设置地址；单 key 的 `--tap` 先问它。
const DEFAULT_REPO_SETTING: &str = "tap.default";

/// 单 key 的 `--tap` 先问的那个仓库。
///
/// 它不必装进本地：没装就每次走 curl，装了就读那份本地索引。名字与
/// `<user>/<repo>` 同一套写法——`byk-` 前缀在这里也不回读，所以
/// `fcbyk/tap` 指的是 GitHub 上的 `fcbyk/byk-tap`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DefaultRepo {
    user: String,
    repo: String,
}

impl DefaultRepo {
    /// 值原样当逻辑名字：`fcbyk/tap` 是 `fcbyk/byk-tap`，`fcbyk/byk-tap` 是
    /// `fcbyk/byk-byk-tap`。
    pub(super) fn parse(value: &str) -> Option<Self> {
        let (user, repo) = value.split_once('/')?;
        (valid_component(user) && valid_component(repo)).then(|| Self {
            user: user.to_string(),
            repo: repo.to_string(),
        })
    }

    pub(crate) fn user(&self) -> &str {
        &self.user
    }

    pub(crate) fn repo(&self) -> &str {
        &self.repo
    }

    /// `fcbyk/tap`；报错与 `list` 都只写这一种形式。
    pub(crate) fn name(&self) -> String {
        format!("{}/{}", self.user, self.repo)
    }
}

/// `tap.default` 的当前值；没配置（或手写坏了）就是没有默认仓库。
///
/// 没有默认仓库时，单 key 的查找只看本地索引——先问谁、命中就停这类优先级
/// 一律不存在，配置它才有。
pub(crate) fn default_repo(layout: &PathLayout) -> Option<DefaultRepo> {
    let value = layout.config().value(DEFAULT_REPO_SETTING)?;
    DefaultRepo::parse(value.as_str()?)
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    // `tap add -h` 是动词的帮助页，不是一次 `add`
    if let Some(info) = requested_verb_help(VERBS, args) {
        return write_stdout(render_verb_help(info, layout).as_bytes());
    }

    let Some((verb, rest)) = args.split_first() else {
        // 裸调用扫盘：对仓库清单来说「现在装了什么」才是高频动作，
        // 「我还能做什么」交给 `-h`。
        return list(layout);
    };

    match verb.as_str() {
        "-h" | "--help" => write_stdout(render_help(layout).as_bytes()),
        "list" => {
            expect_count(rest, 0, "list takes no arguments")?;
            list(layout)
        }
        "add" => add(rest, layout),
        "update" => update(rest, layout),
        "remove" => {
            let spec = single_argument(rest, "remove takes one repository, e.g. aaa/bb")?;
            remove(spec, layout)
        }
        other => Err(unknown_command(other)),
    }
}

/// 一次安装的仓库标识：`<user>/<repo>[@<ref>] [<git-url>]`。
///
/// `key` 是逻辑名字；目录是 `<tap>/<user>/byk-<repo>`，永远不带 `@<ref>`。给了
/// `<git-url>` 时它才是真正的来源；`user/repo` 只是本地名字，与那个地址没有
/// 从属关系——所以不校验两者是否对应，跟 `brew tap user/repo URL` 一样。
#[derive(Debug)]
struct Repo {
    key: String,
    user: String,
    repo: String,
    reference: String,
    url: Option<String>,
}

fn parse_repo(spec: &str, url: Option<&str>) -> Result<Repo, String> {
    let (name, reference) = match spec.split_once('@') {
        Some((name, reference)) => {
            if !valid_reference(reference) {
                return Err(format!(
                    "Invalid ref: {:?}\nHint: write `<user>/<repo>@<ref>`, e.g. `aaa/bb@v1`",
                    reference
                ));
            }
            (name, reference)
        }
        None => (spec, DEFAULT_REF),
    };

    let Some((user, repo)) = name.split_once('/') else {
        return Err(shape_error());
    };
    // 名字原样就是逻辑名字；前缀只影响 GitHub 地址与目录，不在这里去掉
    if !valid_component(user) {
        return Err(invalid_component("user", user));
    }
    if !valid_component(repo) {
        return Err(invalid_component("repo", repo));
    }
    if let Some(url) = url
        && !valid_source(url)
    {
        return Err(invalid_source(url));
    }

    Ok(Repo {
        key: format!("{user}/{repo}"),
        user: user.to_string(),
        repo: repo.to_string(),
        reference: reference.to_string(),
        url: url.map(str::to_string),
    })
}

/// 目录名同时是 URL 的一段，所以只放行两边都安全的字符。
fn valid_component(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// ref 只进 URL 或 `git fetch` 的位置参数，允许 `feature/x` 这种带斜杠的分支名，
/// 但不许控制字符与空白，也不许以 `-` 开头——那会被 git 当成选项。
fn valid_reference(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.starts_with('-')
        && !value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '@')
}

fn shape_error() -> String {
    "Tap repository must be <user>/<repo>[@<ref>]\nHint: e.g. `aaa/bb` or `aaa/bb@v1`".to_string()
}

fn invalid_component(kind: &str, value: &str) -> String {
    format!(
        "Invalid repository {}: {:?}\nHint: use letters, digits, `.`, `-`, and `_`",
        kind, value
    )
}

/// 自定义来源只要求「不像一个选项」：其余原样交给 git，任何 git 能克隆的地址都收。
///
/// 不设协议白名单——`brew tap user/repo URL` 也是这么做的，`ext::` 那类会让 URL
/// 变成命令的形态 git 自己就拒绝（`transport 'ext' not allowed`）。
fn valid_source(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn invalid_source(value: &str) -> String {
    format!(
        "Invalid source: {:?}\nHint: pass a git URL or path without spaces, and it cannot start with `-`",
        value
    )
}

/// 来源地址 → `list` 里的 origin：GitHub 写作 `github`，其余取 host，没有 host 的
/// （`file://`、本地路径）记 `local`。
fn origin_of(url: &str) -> String {
    match host_of(url) {
        host if host.eq_ignore_ascii_case("github.com") => ORIGIN.to_string(),
        host => host,
    }
}

fn host_of(url: &str) -> String {
    let rest = if url.starts_with("file://") {
        return LOCAL_ORIGIN.to_string();
    } else if let Some((_, rest)) = url.split_once("://") {
        rest
    } else if let Some((_, rest)) = url.split_once('@') {
        // scp 风格：`git@host:path`
        rest
    } else {
        // 本地路径
        return LOCAL_ORIGIN.to_string();
    };

    let authority = rest.split(['/', '\\']).next().unwrap_or(rest);
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = host.split_once(':').map(|(host, _)| host).unwrap_or(host);

    if host.is_empty() {
        LOCAL_ORIGIN.to_string()
    } else {
        host.to_ascii_lowercase()
    }
}

/// 安装一份仓库：克隆、校验、记下 ref。目录本身就是那份安装记录。
fn add(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let (spec, url) = match args {
        [spec] => (spec.as_str(), None),
        [spec, url] => (spec.as_str(), Some(url.as_str())),
        _ => {
            return Err(
                "add takes one repository and an optional git URL\nHint: e.g. `byk -c tap add aaa/bb` or `byk -c tap add aaa/bb https://git.example.com/aaa/bb.git`"
                    .to_string(),
            );
        }
    };

    let repo = parse_repo(spec, url)?;
    let dir = repo_dir(&repo.user, &repo.repo, layout);

    if dir.exists() {
        return Err(format!(
            "Tap repository already exists: {}\nHint: remove it first with `byk -c tap remove {}`",
            dir.display(),
            repo.key
        ));
    }

    match &repo.url {
        Some(url) => eprintln!("Cloning {}@{} from {}", repo.key, repo.reference, url),
        None => eprintln!("Cloning {}@{}", repo.key, repo.reference),
    }
    fetch::install(&repo, layout)?;

    eprintln!("Installed {} to {}", repo.key, dir.display());
    eprintln!(
        "Hint: `clone --tap {}/<key>` now resolves through it",
        repo.key
    );
    Ok(())
}

/// 拉上游：不给参数就更新扫到的每一份，给一份就只更新它。
///
/// ref 跟着 checkout 里的 `byk.ref` 走——`update aaa/bb` 不会因为命令行没写
/// `@v1` 就跑回默认分支。
fn update(args: &[String], layout: &PathLayout) -> Result<(), String> {
    match args {
        [] => update_all(layout),
        [spec] => {
            let repo = parse_repo(spec, None)?;
            let dir = repo_dir(&repo.user, &repo.repo, layout);
            if !dir.is_dir() {
                return Err(not_installed(&repo.key, layout));
            }

            let reference = installed_ref(&dir, &repo.key)?;
            let change = fetch::update(&repo.key, &reference, &dir)?;
            print_change(&repo.key, &change);
            Ok(())
        }
        _ => Err(
            "update takes one repository, or none to update every repository\nHint: e.g. `byk -c tap update` or `byk -c tap update aaa/bb`"
                .to_string(),
        ),
    }
}

/// 整批更新：一份失败不拦下其余，逐条说完再把失败的键合成一句退出码 1。
fn update_all(layout: &PathLayout) -> Result<(), String> {
    let found = scan(&layout.tap_dir()).found;
    if found.is_empty() {
        eprintln!("No repositories installed");
        eprintln!("Hint: install one with `byk -c tap add aaa/bb`");
        return Ok(());
    }

    let mut failed: Vec<&str> = Vec::new();
    for entry in &found {
        let outcome = installed_ref(&entry.dir, &entry.key)
            .and_then(|reference| fetch::update(&entry.key, &reference, &entry.dir))
            .inspect(|change| print_change(&entry.key, change));

        if let Err(message) = outcome {
            eprintln!("{}", message);
            failed.push(&entry.key);
        }
    }

    if failed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Failed to update {} of {} tap repositories: {}",
        failed.len(),
        found.len(),
        failed.join(", ")
    ))
}

/// 更新要用的 ref：checkout 里记的那份，没有就是 HEAD。
///
/// 它来自 `.git/config`，所以先验一遍——`git fetch` 会把 `-oops` 当成选项。
fn installed_ref(dir: &Path, key: &str) -> Result<String, String> {
    let Some(checkout) = read_checkout(dir) else {
        return Ok(DEFAULT_REF.to_string());
    };
    let reference = checkout.reference();
    if valid_reference(reference) {
        return Ok(reference.to_string());
    }
    Err(format!(
        "Invalid ref in {}: {:?}\nHint: set it with `git -C {} config byk.ref <ref>`, or `byk -c tap remove {}` and add it again",
        dir.join(".git").join("config").display(),
        reference,
        dir.display(),
        key
    ))
}

fn print_change(key: &str, change: &fetch::Change) {
    if change.is_new() {
        eprintln!(
            "Updated {} ({} → {})",
            key,
            change.from.dimmed(),
            change.to.dimmed()
        );
    } else {
        eprintln!("{} is already up to date", key);
    }
}

/// 删目录。目录就是安装记录，删掉即卸载；空的 user 目录一起清。
fn remove(spec: &str, layout: &PathLayout) -> Result<(), String> {
    let repo = parse_repo(spec, None)?;
    let dir = repo_dir(&repo.user, &repo.repo, layout);

    match fs::remove_dir_all(&dir) {
        Ok(()) => eprintln!("Removed {}", dir.display()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(not_installed(&repo.key, layout));
        }
        Err(e) => return Err(format!("Failed to delete {}: {}", dir.display(), e)),
    }

    // 空的 user 目录留着只会让 `ls tap/` 变脏；删不掉（非空、被占用）不算错
    let _ = fs::remove_dir(layout.tap_dir().join(&repo.user));
    Ok(())
}

fn list(layout: &PathLayout) -> Result<(), String> {
    write_stdout(render_list(layout).as_bytes())
}

fn render_list(layout: &PathLayout) -> String {
    let mut output = String::from("\n");
    output.push_str(&header(layout));
    output.push('\n');

    let found = scan(&layout.tap_dir()).found;
    if found.is_empty() {
        output.push_str(&format!(
            "  No repositories installed\n  {}\n",
            "Hint: install one with `byk -c tap add aaa/bb`".dimmed()
        ));
        return output;
    }

    let rows: Vec<Row> = found.iter().map(Row::new).collect();
    let key_width = column_width(rows.iter().map(|row| row.key.as_str()), "repo");
    let origin_width = column_width(rows.iter().map(|row| row.origin.as_str()), "origin");
    let ref_width = column_width(rows.iter().map(|row| row.reference.as_str()), "ref");

    output.push_str(
        &format!(
            "  {}  {}  {}  {}\n",
            pad("repo", key_width),
            pad("origin", origin_width),
            pad("ref", ref_width),
            "state"
        )
        .dimmed()
        .to_string(),
    );

    for row in &rows {
        let state = if row.ready {
            "ok".green()
        } else {
            "no index".yellow()
        };
        output.push_str(&format!(
            "  {}  {}  {}  {}\n",
            pad(&row.key, key_width).cyan().bold(),
            pad(&row.origin, origin_width),
            pad(&row.reference, ref_width),
            state
        ));
    }
    output
}

/// `list` 的一行：名字来自路径，来源与 ref 来自 checkout 自己。
struct Row {
    key: String,
    origin: String,
    reference: String,
    /// 仓库根有没有 `byk.tap.json`；没有的话 `--tap` 用不到它。
    ready: bool,
}

impl Row {
    fn new(entry: &Found) -> Self {
        let checkout = read_checkout(&entry.dir);
        let origin = checkout
            .as_ref()
            .and_then(|checkout| checkout.url.as_deref())
            .map(origin_of)
            .unwrap_or_else(|| "?".to_string());
        let reference = checkout
            .as_ref()
            .map(|checkout| checkout.reference().to_string())
            .unwrap_or_else(|| "?".to_string());

        Self {
            key: entry.key.clone(),
            origin,
            reference,
            ready: entry.dir.join(INDEX_FILE).is_file(),
        }
    }
}

fn render_help(layout: &PathLayout) -> String {
    let commands: Vec<(String, &'static str)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description))
        .collect();

    let mut output = String::from("\n");
    output.push_str(&header(layout));
    output.push_str(&format!("{} {}\n\n", "Usage:".green().bold(), USAGE));
    output.push_str(&table::section("Options:", &help_options()));
    output.push('\n');
    output.push_str(&table::section("Commands:", &commands));
    output.push('\n');
    output
}

/// 三页共用的头：仓库目录，以及单 key 先问哪个仓库。
fn header(layout: &PathLayout) -> String {
    let default = default_repo(layout).map(|repo| repo.name());
    format!(
        "{} {}\n{} {}\n",
        "Tap:".green().bold(),
        layout.tap_dir().display(),
        "Default:".green().bold(),
        default.unwrap_or_else(|| "none".to_string())
    )
}

/// 单个动词的帮助页；`add` 额外列出第二个参数能接受的地址形态。
pub(crate) fn render_verb_help(info: &VerbInfo, layout: &PathLayout) -> String {
    let mut output = render_verb_page(BASE, info, &header(layout));
    if info.name == "add" {
        output.push('\n');
        output.push_str(&table::section("Sources:", &add_sources()));
        output.push_str(
            "  Omitting it uses `https://github.com/<user>/byk-<repo>.git`; `<ref>` defaults\n  to HEAD and may contain `/`.\n",
        );
    }
    output.push('\n');
    output
}

fn add_sources() -> Vec<(String, &'static str)> {
    vec![(
        "<git-url>".to_string(),
        "Passed to `git clone` verbatim: https://, ssh://, git@host:path, file://, or a local path",
    )]
}

/// 仓库目录：`<tap>/<user>/byk-<repo>`。
fn repo_dir(user: &str, repo: &str, layout: &PathLayout) -> PathBuf {
    dir_of(&layout.tap_dir(), user, repo)
}

fn column_width<'a>(values: impl Iterator<Item = &'a str>, header: &str) -> usize {
    values
        .map(get_display_width)
        .max()
        .unwrap_or(0)
        .max(get_display_width(header))
}

fn pad(text: &str, width: usize) -> String {
    format!(
        "{}{}",
        text,
        " ".repeat(width.saturating_sub(get_display_width(text)))
    )
}

/// 扫盘得到的一份仓库：目录位置就是身份。
pub(crate) struct Found {
    pub(crate) key: String,
    pub(crate) dir: PathBuf,
}

/// 一次扫盘的结果；`warnings` 只有 `--tap` 会打出来。
pub(crate) struct Scan {
    pub(crate) found: Vec<Found>,
    pub(crate) root_exists: bool,
    pub(crate) warnings: Vec<String>,
}

/// 扫 `tap/<user>/byk-<repo>` 两层，按名字排序。
///
/// 只认带 `byk-` 前缀的目录：不带前缀的（旧布局、手放的）不是 byk 放的，跳过。
/// 目录里的东西一概不看——有没有 `byk.tap.json` 是 `list` 与 `--tap` 各自的事。
pub(crate) fn scan(tap_dir: &Path) -> Scan {
    let mut scan = Scan {
        found: Vec::new(),
        root_exists: false,
        warnings: Vec::new(),
    };

    let users = match fs::read_dir(tap_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return scan,
        Err(e) => {
            scan.warnings.push(format!(
                "Warning: failed to read local tap directory {}: {e}",
                tap_dir.display()
            ));
            return scan;
        }
    };
    scan.root_exists = true;

    let mut user_paths = Vec::new();
    for entry in users {
        match entry {
            Ok(entry) => user_paths.push(entry.path()),
            Err(e) => scan.warnings.push(format!(
                "Warning: failed to read an entry in {}: {e}",
                tap_dir.display()
            )),
        }
    }
    user_paths.sort();

    for user_path in user_paths {
        let Some(user) = user_path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !valid_component(user) || !user_path.is_dir() {
            continue;
        }

        let Ok(repos) = fs::read_dir(&user_path) else {
            continue;
        };
        for entry in repos.flatten() {
            let name = entry.file_name();
            let Some(dir_name) = name.to_str() else {
                continue;
            };
            let Some(repo) = logical_name(dir_name) else {
                continue;
            };
            let dir = entry.path();
            if !valid_component(repo) || !dir.is_dir() {
                continue;
            }
            scan.found.push(Found {
                key: format!("{user}/{repo}"),
                dir,
            });
        }
    }

    scan.found.sort_by(|a, b| a.key.cmp(&b.key));
    scan
}

/// checkout 自己记着的两件事：来源地址与安装时钉住的 ref。
///
/// 没有账本，这两项只能从仓库里读：`remote.origin.url` 是 `git clone` 写的，
/// `byk.ref` 是 `add` 写的。它们都在 `.git/config` 里——不在工作区，所以
/// `git status` 与 `reset --hard` 都不会碰到。
struct Checkout {
    url: Option<String>,
    /// 钉住的 ref；默认 HEAD 不写，没有这个键就是 HEAD。
    reference: Option<String>,
}

impl Checkout {
    fn reference(&self) -> &str {
        self.reference.as_deref().unwrap_or(DEFAULT_REF)
    }
}

/// 读 `.git/config`；不是一个 git checkout 就是 `None`。
fn read_checkout(dir: &Path) -> Option<Checkout> {
    let text = fs::read_to_string(dir.join(".git").join("config")).ok()?;
    let mut section = String::new();
    let mut checkout = Checkout {
        url: None,
        reference: None,
    };

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            section = section_name(name);
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = unquote(value.trim());
        match (section.as_str(), key.trim().to_ascii_lowercase().as_str()) {
            ("remote.origin", "url") => checkout.url.get_or_insert(value),
            ("byk", "ref") => checkout.reference.get_or_insert(value),
            _ => continue,
        };
    }

    Some(checkout)
}

/// `[remote "origin"]` → `remote.origin`；`[byk]` → `byk`。
fn section_name(raw: &str) -> String {
    match raw.split_once(char::is_whitespace) {
        Some((name, sub)) => format!(
            "{}.{}",
            name.to_ascii_lowercase(),
            sub.trim().trim_matches('"').to_ascii_lowercase()
        ),
        None => raw.trim().to_ascii_lowercase(),
    }
}

/// git 只在值含 `#`、`;` 或空白时才加引号，两种形态都要能读。
fn unquote(value: &str) -> String {
    match value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(inner) => inner.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => value.to_string(),
    }
}

fn not_installed(key: &str, layout: &PathLayout) -> String {
    let installed: Vec<String> = scan(&layout.tap_dir())
        .found
        .into_iter()
        .map(|entry| entry.key)
        .collect();
    let installed = if installed.is_empty() {
        "(none)".to_string()
    } else {
        installed.join(", ")
    };
    format!(
        "Tap repository is not installed: {:?}\nInstalled: {}",
        key, installed
    )
}

/// 补全用：扫到的仓库键（`user/repo`），按名字排序。
pub(crate) fn installed_repo_keys(layout: &PathLayout) -> Vec<String> {
    scan(&layout.tap_dir())
        .found
        .into_iter()
        .map(|entry| entry.key)
        .collect()
}

/// 补全说明：本命令的动词。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    VERBS
        .iter()
        .find(|info| info.name == candidate)
        .map(|info| info.description)
}

/// 补全候选：动词，以及 `remove` / `update` 认的已安装仓库。
///
/// `add` 的来源在远端，没有候选。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        return if partial.starts_with('-') {
            help_flag_candidates(partial)
        } else {
            verb_candidates(VERBS, partial)
        };
    };
    if !matches!(verb, "list" | "add" | "update" | "remove") {
        return Vec::new();
    }
    if partial.starts_with('-') {
        return help_flag_candidates(partial);
    }
    if !args[1..].is_empty() {
        return Vec::new();
    }
    if matches!(verb, "remove" | "update") {
        return installed_repo_keys(layout)
            .into_iter()
            .filter(|key| key.starts_with(partial))
            .collect();
    }
    Vec::new()
}

fn unknown_command(command: &str) -> String {
    format!(
        "Unknown command: {:?}\nAvailable: {}",
        command,
        VERBS
            .iter()
            .map(|info| info.name)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn single_argument<'a>(args: &'a [String], message: &str) -> Result<&'a str, String> {
    expect_count(args, 1, message)?;
    Ok(&args[0])
}

fn expect_count(args: &[String], expected: usize, message: &str) -> Result<(), String> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    /// 在目录里摆一份 checkout：索引文件 + `.git/config` 里 clone 会写的两行。
    fn checkout(dir: &std::path::Path, url: &str, reference: Option<&str>) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(INDEX_FILE), r#"{"build": "b.byk.json"}"#).unwrap();

        let mut config = format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n");
        if let Some(reference) = reference {
            config.push_str(&format!("[byk]\n\tref = {reference}\n"));
        }
        let git = dir.join(".git");
        fs::create_dir_all(&git).unwrap();
        fs::write(git.join("config"), config).unwrap();
    }

    /// 装好一份「已经在盘上」的仓库，绕开网络。
    fn fake_install(layout: &PathLayout, key: &str) {
        let (user, repo) = key.split_once('/').unwrap();
        checkout(
            &repo_dir(user, repo, layout),
            "https://github.com/aaa/byk-bb.git",
            None,
        );
    }

    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next();
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    #[test]
    fn parses_user_and_repo_with_an_optional_ref() {
        let plain = parse_repo("aaa/bb", None).unwrap();
        assert_eq!(plain.key, "aaa/bb");
        assert_eq!(plain.user, "aaa");
        assert_eq!(plain.repo, "bb");
        assert_eq!(plain.reference, "HEAD");

        let pinned = parse_repo("aaa/bb@v1", None).unwrap();
        assert_eq!(pinned.key, "aaa/bb", "key 永远不带 ref");
        assert_eq!(pinned.reference, "v1");

        assert_eq!(
            parse_repo("aaa/bb@feature/x", None).unwrap().reference,
            "feature/x"
        );
    }

    #[test]
    fn adds_the_prefix_once_instead_of_stripping_it() {
        // 前缀只加不回读：`aaa/byk-bb` 指的是 GitHub 上的 `aaa/byk-byk-bb`
        let plain = parse_repo("aaa/bb", None).unwrap();
        let prefixed = parse_repo("aaa/byk-bb", None).unwrap();

        assert_eq!(plain.key, "aaa/bb");
        assert_eq!(plain.repo, "bb");
        assert_eq!(prefixed.key, "aaa/byk-bb");
        assert_eq!(prefixed.repo, "byk-bb");
    }

    #[test]
    fn the_directory_carries_the_prefix_while_the_key_does_not() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let repo = parse_repo("aaa/bb", None).unwrap();

        assert_eq!(repo.key, "aaa/bb");
        assert_eq!(
            repo_dir(&repo.user, &repo.repo, &layout),
            layout.tap_dir().join("aaa").join("byk-bb")
        );
    }

    #[test]
    fn rejects_shapes_that_cannot_be_paths() {
        for bad in [
            "",
            "aaa",
            "aaa/",
            "/bb",
            "aaa/bb/cc",
            "aaa/./bb",
            "./bb",
            "../bb",
            "aaa/..",
            "aaa/bb@",
            "aaa/bb@@v1",
            "aaa/bb@-oops",
            "a b/bb",
        ] {
            assert!(parse_repo(bad, None).is_err(), "{bad}");
        }
    }

    #[test]
    fn accepts_any_source_git_can_clone() {
        for url in [
            "https://gitlab.com/a/b.git",
            "ssh://git@host/a/b.git",
            "git@host:a/b.git",
            "file:///srv/taps/b",
            "/Users/coke/src/tap",
            "./relative",
        ] {
            assert!(parse_repo("aaa/bb", Some(url)).is_ok(), "{url} 应该可以");
        }

        for bad in ["", "-oops", "--upload-pack=sh", "a b", "a\tb"] {
            let err = parse_repo("aaa/bb", Some(bad)).unwrap_err();
            assert!(err.starts_with("Invalid source:"), "{bad}: {err}");
        }
    }

    #[test]
    fn derives_a_display_origin_from_the_source() {
        assert_eq!(origin_of("https://github.com/aaa/bb.git"), "github");
        assert_eq!(origin_of("https://gitlab.com/aaa/bb.git"), "gitlab.com");
        assert_eq!(origin_of("git@gitlab.com:aaa/bb.git"), "gitlab.com");
        assert_eq!(origin_of("https://host:8443/x"), "host");
        assert_eq!(origin_of("file:///srv/taps/bb"), "local");
        assert_eq!(origin_of("/Users/coke/src/tap"), "local");
        assert_eq!(origin_of("./relative/tap"), "local");
    }

    // ---------- 扫盘 ----------

    #[test]
    fn scans_only_prefixed_repository_directories() {
        let temp = tempfile::tempdir().unwrap();
        let tap = temp.path().join("tap");
        fake_install(&layout(&temp), "ccc/dd");
        // 不带前缀的目录不是这个布局；`byk.tap.json` 也不是目录
        fs::create_dir_all(tap.join("aaa").join("bb")).unwrap();
        fs::create_dir_all(tap.join("aaa").join("byk-")).unwrap();

        let scan = scan(&tap);

        assert!(scan.root_exists);
        let keys: Vec<&str> = scan.found.iter().map(|found| found.key.as_str()).collect();
        assert_eq!(keys, ["ccc/dd"]);
    }

    #[test]
    fn a_missing_tap_root_is_an_empty_scan() {
        let temp = tempfile::tempdir().unwrap();

        let scan = scan(&temp.path().join("nope"));

        assert!(!scan.root_exists);
        assert!(scan.found.is_empty());
    }

    #[test]
    fn reads_origin_and_ref_from_the_checkout() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("byk-bb");
        checkout(&dir, "ssh://git@git.example.com/my/tools.git", Some("v1"));

        let checkout = read_checkout(&dir).unwrap();

        assert_eq!(
            checkout.url.as_deref(),
            Some("ssh://git@git.example.com/my/tools.git")
        );
        assert_eq!(checkout.reference(), "v1");
    }

    #[test]
    fn an_unpinned_checkout_follows_head() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("byk-bb");
        checkout(&dir, "https://github.com/aaa/byk-bb.git", None);

        assert_eq!(read_checkout(&dir).unwrap().reference(), "HEAD");
        assert!(read_checkout(&temp.path().join("nope")).is_none());
    }

    #[test]
    fn a_quoted_config_value_keeps_its_content() {
        let temp = tempfile::tempdir().unwrap();
        let git = temp.path().join(".git");
        fs::create_dir_all(&git).unwrap();
        fs::write(
            git.join("config"),
            "[remote \"origin\"]\n\turl = \"https://host/a#b\"\n[byk]\n\tref = \"v1\"\n",
        )
        .unwrap();

        let checkout = read_checkout(temp.path()).unwrap();

        assert_eq!(checkout.url.as_deref(), Some("https://host/a#b"));
        assert_eq!(checkout.reference(), "v1");
    }

    // ---------- add / remove / update ----------

    #[test]
    fn add_refuses_to_overwrite_an_existing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "aaa/bb");

        let err = add(&args(&["aaa/bb"]), &layout).unwrap_err();
        assert!(err.starts_with("Tap repository already exists:"), "{err}");
        assert!(err.contains("byk -c tap remove aaa/bb"), "{err}");
    }

    #[test]
    fn remove_deletes_the_directory() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "aaa/bb");
        let dir = repo_dir("aaa", "bb", &layout);

        remove("aaa/bb", &layout).unwrap();

        assert!(!dir.exists());
        assert!(
            !layout.tap_dir().join("aaa").exists(),
            "空的 user 目录也该清掉"
        );
    }

    #[test]
    fn remove_deletes_whatever_lives_at_the_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        // 手工拷进来的目录：没有 .git，也不是 add 装的
        let manual = repo_dir("ccc", "dd", &layout);
        fs::create_dir_all(&manual).unwrap();

        remove("ccc/dd", &layout).unwrap();

        assert!(!manual.exists(), "目录就是安装记录，删掉即卸载");
    }

    #[test]
    fn remove_says_what_is_installed_when_the_name_is_free() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "aaa/bb");

        let err = remove("ccc/dd", &layout).unwrap_err();

        assert!(
            err.starts_with("Tap repository is not installed: \"ccc/dd\""),
            "{err}"
        );
        assert!(err.contains("Installed: aaa/bb"), "{err}");
    }

    #[test]
    fn update_refuses_a_name_without_a_directory() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let err = update(&args(&["aaa/bb"]), &layout).unwrap_err();

        assert!(err.starts_with("Tap repository is not installed"), "{err}");
        assert!(err.contains("Installed: (none)"), "{err}");
    }

    #[test]
    fn update_says_so_when_nothing_is_installed() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert!(update(&args(&[]), &layout).is_ok(), "空目录不算失败");
    }

    #[test]
    fn update_reads_the_ref_from_the_checkout() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "aaa/bb");
        let dir = repo_dir("aaa", "bb", &layout);
        checkout(&dir, "https://github.com/aaa/byk-bb.git", Some("v1"));

        assert_eq!(installed_ref(&dir, "aaa/bb").unwrap(), "v1");
    }

    #[test]
    fn update_rejects_a_ref_git_would_read_as_an_option() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let dir = repo_dir("aaa", "bb", &layout);
        checkout(&dir, "https://github.com/aaa/byk-bb.git", Some("-oops"));

        let err = installed_ref(&dir, "aaa/bb").unwrap_err();

        assert!(err.starts_with("Invalid ref in "), "{err}");
        assert!(err.contains("git -C "), "{err}");
        assert!(err.contains("byk -c tap remove aaa/bb"), "{err}");
    }

    // ---------- list ----------

    #[test]
    fn list_reads_names_from_the_directory_and_meta_from_the_checkout() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "aaa/bb");

        let text = strip_ansi(&render_list(&layout));

        assert!(text.contains("aaa/bb"), "{text}");
        assert!(text.contains("github"), "{text}");
        assert!(text.contains("HEAD"), "{text}");
        assert!(text.contains("ok"), "{text}");
        assert!(!text.contains("Index:"), "没有账本就没有 Index 行");
    }

    #[test]
    fn list_marks_a_directory_without_an_index() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir_all(layout.tap_dir().join("ccc").join("byk-dd")).unwrap();

        let text = strip_ansi(&render_list(&layout));

        assert!(text.contains("ccc/dd"), "{text}");
        assert!(text.contains("no index"), "{text}");
    }

    #[test]
    fn list_says_how_to_install_when_empty() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = strip_ansi(&render_list(&layout));

        assert!(text.contains("No repositories installed"), "{text}");
        assert!(text.contains("byk -c tap add aaa/bb"), "{text}");
    }

    #[test]
    fn list_sorts_by_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "ccc/dd");
        fake_install(&layout, "aaa/bb");

        let text = strip_ansi(&render_list(&layout));
        assert!(text.find("aaa/bb").unwrap() < text.find("ccc/dd").unwrap());
    }

    // ---------- 帮助 / 补全 ----------

    #[test]
    fn help_lists_every_command() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = strip_ansi(&render_help(&layout));
        assert!(text.contains("Usage: byk -c tap [OPTIONS] [COMMAND] [ARGS]..."));
        assert!(text.contains("Default: none"), "{text}");
        assert!(text.contains("  list    Show every installed repository"));
        assert!(text.contains("  add     Install a repository"), "{text}");
        assert!(
            text.contains("  update  Pull the latest commits from upstream"),
            "{text}"
        );
        assert!(text.contains("  remove  Delete an installed repository"));
    }

    #[test]
    fn add_help_lists_the_url_and_ref_rules() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let info = VERBS.iter().find(|info| info.name == "add").unwrap();

        let text = strip_ansi(&render_verb_help(info, &layout));

        assert!(text.contains("Usage: byk -c tap add [OPTIONS] <user>/<repo>[@<ref>] [<git-url>]"));
        assert!(text.contains("\nSources:\n"));
        assert!(text.contains("Passed to `git clone` verbatim"));
        assert!(text.contains("Omitting it uses `https://github.com/<user>/byk-<repo>.git`"));
        assert!(text.contains("<ref>` defaults"));
    }

    #[test]
    fn other_verb_help_has_no_sources_section() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let info = VERBS.iter().find(|info| info.name == "remove").unwrap();

        let text = strip_ansi(&render_verb_help(info, &layout));

        assert!(text.contains("Usage: byk -c tap remove [OPTIONS] <user>/<repo>"));
        assert!(!text.contains("Sources:"), "{text}");
    }

    #[test]
    fn completion_lists_what_the_directory_shows() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "ccc/dd");
        fake_install(&layout, "aaa/bb");

        assert_eq!(installed_repo_keys(&layout), ["aaa/bb", "ccc/dd"]);
    }

    #[test]
    fn completion_lists_verbs_and_installed_repos() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fake_install(&layout, "aaa/bb");

        assert_eq!(
            complete(&[], "", &layout),
            ["list", "add", "update", "remove"]
        );
        // `remove` / `update` 认已安装的仓库；`add` 的来源在远端
        assert_eq!(complete(&args(&["remove"]), "", &layout), ["aaa/bb"]);
        assert!(complete(&args(&["add"]), "a", &layout).is_empty());
        assert_eq!(complete(&args(&[]), "-", &layout), ["--help", "-h"]);
    }

    #[test]
    fn rejects_bad_arity_before_touching_anything() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            run(&args(&["list", "extra"]), &layout).unwrap_err(),
            "list takes no arguments"
        );
        assert_eq!(
            run(&args(&["add"]), &layout).unwrap_err(),
            "add takes one repository and an optional git URL\nHint: e.g. `byk -c tap add aaa/bb` or `byk -c tap add aaa/bb https://git.example.com/aaa/bb.git`"
        );
        assert_eq!(
            run(&args(&["update", "aaa/bb", "ccc/dd"]), &layout).unwrap_err(),
            "update takes one repository, or none to update every repository\nHint: e.g. `byk -c tap update` or `byk -c tap update aaa/bb`"
        );
        assert_eq!(
            run(&args(&["remove"]), &layout).unwrap_err(),
            "remove takes one repository, e.g. aaa/bb"
        );
        assert!(!layout.tap_dir().exists(), "参数不对不该建目录");
    }

    #[test]
    fn unknown_command_lists_verbs() {
        assert_eq!(
            unknown_command("delete"),
            "Unknown command: \"delete\"\nAvailable: list, add, update, remove"
        );
    }

    #[test]
    fn there_is_no_default_repository_until_it_is_configured() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(default_repo(&layout), None);
        assert!(header(&layout).contains("Default: none"));
    }

    #[test]
    fn the_default_repository_follows_the_setting() {
        let temp = tempfile::tempdir().unwrap();
        // 设置值原样当逻辑名字：`my/tools` 在 GitHub 上是 `my/byk-tools`
        fs::write(
            temp.path().join("byk.config.json"),
            r#"{"tap": {"default": "my/tools"}}"#,
        )
        .unwrap();
        let layout = layout(&temp);

        let repo = default_repo(&layout).unwrap();

        assert_eq!(repo.name(), "my/tools");
        assert_eq!(repo.user(), "my");
        assert_eq!(repo.repo(), "tools");
        // 自己写上前缀不会读回：那指的是 `my/byk-byk-tools`
        let pinned = DefaultRepo::parse("my/byk-tools").unwrap();
        assert_eq!(pinned.name(), "my/byk-tools");
    }

    #[test]
    fn a_setting_that_cannot_be_a_repository_means_no_default() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(
            temp.path().join("byk.config.json"),
            r#"{"tap": {"default": "not a repository"}}"#,
        )
        .unwrap();
        let layout = layout(&temp);

        assert_eq!(default_repo(&layout), None);
    }
}
