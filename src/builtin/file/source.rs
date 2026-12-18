//! 别名文件来源解析：`work@name` / `alias@name` / 路径，link 与 clone 共用。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::builtin::file::io::path::target_path;
use crate::builtin::file::spec::invalid_stem_message;
use crate::i18n::{tr, trf};
use crate::model::{ALIAS_SUFFIX, PathLayout, alias_file_name, alias_stem};
use crate::resolve::validate_filename;
use crate::utils::path::{canonical, expand_home};

/// 已读取并校验的来源内容。
#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) label: String,
    pub(crate) data: Vec<u8>,
    /// 来源的绝对地址：远程是 URL，本地是规范化后的路径。
    ///
    /// `merge` 靠它判断来源能否给出相对路径的基准：只有本机来源的目录才有意义。
    pub(crate) origin: Origin,
}

/// 一个来源的绝对地址：远程 URL，或本机文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    Url(String),
    File(PathBuf),
}

impl Origin {
    /// 展示用的字面量。本地路径统一 `/` 分隔，Windows 也一样。
    pub(crate) fn as_str(&self) -> String {
        match self {
            Self::Url(url) => url.clone(),
            Self::File(path) => path.to_string_lossy().replace('\\', "/"),
        }
    }
}

/// 解析链接目标：只接受本地文件；URL 与前缀来源明确拒绝并提示用 clone。
pub(crate) fn resolve(spec: &str, layout: &PathLayout) -> Result<PathBuf, String> {
    match classify(spec)? {
        SourceKind::Url(_) | SourceKind::Forge(..) => Err(trf!(
            "Remote source is not supported here: {}\nHint: use `byk -c file <file> clone <url>` for URLs",
            "这里不支持远程来源：{}\n提示：URL 请用 `byk -c file <文件> clone <url>`",
            spec
        )),
        SourceKind::Local => load_local(spec, layout).map(|(path, _)| path),
    }
}

/// 读取并校验来源；本地路径返回规范化路径，远程地址通过外部 curl 获取。
///
/// 传输通道（直连 / gh-proxy）从配置读一次，远程请求共用同一个判定：
/// URL 里永远只出现规范上游地址，镜像只在请求那一刻套用。
pub(crate) fn load(spec: &str, layout: &PathLayout) -> Result<Loaded, String> {
    let channel = crate::builtin::file::source::channel(layout);

    match classify(spec)? {
        SourceKind::Url(url) => remote(url, channel),
        SourceKind::Forge(forge, body) => remote(&forge_url(forge, body)?, channel),
        SourceKind::Local => {
            let (path, data) = load_local(spec, layout)?;
            Ok(Loaded {
                label: path.display().to_string(),
                data,
                origin: Origin::File(path),
            })
        }
    }
}

/// 下载并校验一个远程别名文件。
///
/// 标签取脱敏后的地址：带凭证的来源仍然能 clone，但凭证不会进日志。
fn remote(url: &str, channel: crate::net::Channel) -> Result<Loaded, String> {
    let data = fetch(url, FetchKind::Source, channel)?;
    let display = crate::net::mirror::display_url(url);
    validate(&data, &display)?;
    Ok(Loaded {
        label: display,
        data,
        origin: Origin::Url(url.to_string()),
    })
}

#[derive(Debug)]
enum SourceKind<'a> {
    Local,
    Url(&'a str),
    /// `github:user/repo/path` —— 前缀之后的剩余部分。
    Forge(Forge, &'a str),
}

fn classify(spec: &str) -> Result<SourceKind<'_>, String> {
    if spec.is_empty() {
        return Err(tr!("Source is empty", "来源为空").to_string());
    }
    if let Some((scheme, _)) = spec.split_once("://") {
        return match scheme {
            "http" | "https" => Ok(SourceKind::Url(spec)),
            other => Err(trf!(
                "Unsupported source scheme: {}\nHint: only http and https URLs are supported",
                "不支持的来源协议：{}\n提示：只支持 http 和 https URL",
                other
            )),
        };
    }
    if let Some((head, rest)) = split_prefix(spec) {
        return match Forge::parse(head) {
            Some(forge) => Ok(SourceKind::Forge(forge, rest)),
            None => Err(unknown_prefix(head)),
        };
    }
    Ok(SourceKind::Local)
}

/// 拆出 `github:user/repo` 的前缀；不是前缀形态时返回 `None`。
///
/// 只放行 `[A-Za-z0-9_-]`、长度 ≤16、且 `:` 之后不是 `//` 的词。于是三类
/// 字符串都仍然落回本地路径：`C:/x` 这类盘符、`a//b` 这种手滑，以及
/// `./notes:2024` 这种名字里带冒号的文件。
fn split_prefix(spec: &str) -> Option<(&str, &str)> {
    let (head, rest) = spec.split_once(':')?;
    if head.is_empty() || rest.is_empty() || rest.starts_with("//") || is_drive_path(spec) {
        return None;
    }
    let shaped = head.len() <= 16
        && head
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    shaped.then_some((head, rest))
}

fn is_drive_path(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn unknown_prefix(head: &str) -> String {
    trf!(
        "Unknown source prefix: {}:\nHint: supported prefixes are {}",
        "未知来源前缀：{}：\n提示：支持的前缀是 {}",
        head,
        Forge::NAMES.join(", ")
    )
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Forge {
    Github,
    Gitee,
}

impl Forge {
    /// 来源前缀的名字；顺序即错误提示与补全的展示顺序。
    pub(crate) const NAMES: [&'static str; 2] = ["github", "gitee"];

    pub(crate) fn parse(head: &str) -> Option<Self> {
        match head {
            "github" => Some(Self::Github),
            "gitee" => Some(Self::Gitee),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Github => "GitHub",
            Self::Gitee => "Gitee",
        }
    }

    pub(crate) fn raw_url(self, user: &str, repo: &str, reference: &str, path: &str) -> String {
        match self {
            Self::Github => format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}",
                user, repo, reference, path
            ),
            Self::Gitee => format!(
                "https://gitee.com/{}/{}/raw/{}/{}",
                user, repo, reference, path
            ),
        }
    }
}

/// `user/repo[@ref][#path]` 拆出的公共部分；路径的补全规则交给调用方。
struct ForgeParts<'a> {
    user: &'a str,
    repo: &'a str,
    reference: &'a str,
    path: &'a str,
}

/// 解析前缀糖的公共形状，不碰路径后缀。
///
/// 有 `#` 时 ref 可以含 `/`；没有 `#` 时第三段起才是路径。
fn parse_forge<'a>(forge: Forge, spec: &'a str) -> Result<ForgeParts<'a>, String> {
    let (head, explicit_path) = match spec.split_once('#') {
        Some((head, path)) => (head, Some(path)),
        None => (spec, None),
    };

    let mut parts = head.splitn(if explicit_path.is_some() { 2 } else { 3 }, '/');
    let user = parts.next().unwrap_or("");
    let repo_ref = parts.next().unwrap_or("");
    // `<path>` 可省略：省了就是仓库根，与 `user/repo/` 等价。糖只有这一处——
    // `user/repo/ss` 仍然指 `ss.byk.yml`，省略路径不会让第三段变成目录。
    let old_path = parts.next().unwrap_or("");

    // `github.com/user/repo` 是最容易手滑的形态：三段都能解析，会被当成
    // user=github.com / repo=user / path=repo 去 fetch，只能拿到 404。
    if looks_like_host(user) {
        return Err(host_error(forge, user, &rest_after_host(spec)));
    }
    if user.is_empty() || user == "." || user == ".." || repo_ref.is_empty() {
        return Err(shape_error(forge));
    }

    let (repo, reference) = match repo_ref.split_once('@') {
        Some((repo, reference)) => {
            if repo.is_empty() || reference.is_empty() || repo == "." || repo == ".." {
                return Err(shape_error(forge));
            }
            if reference == "." || reference == ".." || bad_ref_path(reference) {
                return Err(trf!(
                    "Invalid {} ref: {:?}",
                    "{} ref 无效：{:?}",
                    forge.name(),
                    reference
                ));
            }
            (repo, reference)
        }
        None => (repo_ref, "HEAD"),
    };
    // 有 `#` 时 repo 只占一段；含 `/` 说明路径被写在了 `#` 左边。
    if repo.contains('/') {
        return Err(shape_error(forge));
    }

    Ok(ForgeParts {
        user,
        repo,
        reference,
        path: explicit_path.unwrap_or(old_path),
    })
}

/// 把 `<user>/<repo>[@<ref>][#<path>]` 展开为对应平台的 raw URL。
///
/// `#` 之后整段是路径，ref 因此可以含 `/`；没有 `#` 时仍按 `@` / `/` 切分。
/// 只产出规范上游地址：走不走镜像由
/// [`crate::net::Channel`] 在请求那一刻决定，这里不知道通道的存在。
pub(crate) fn forge_url(forge: Forge, spec: &str) -> Result<String, String> {
    let parts = parse_forge(forge, spec)?;
    let (dirs, file) = split_forge_path(forge, parts.path)?;
    Ok(forge_file_url(forge, &parts, &dirs, &file))
}

fn forge_file_url(forge: Forge, parts: &ForgeParts, dirs: &[&str], file: &str) -> String {
    let mut segments = Vec::with_capacity(dirs.len() + 4);
    segments.push(encode_segment(parts.user));
    segments.push(encode_segment(parts.repo));
    segments.push(encode_ref(parts.reference));
    segments.extend(dirs.iter().map(|segment| encode_segment(segment)));
    segments.push(encode_segment(file));

    forge.raw_url(
        &segments[0],
        &segments[1],
        &segments[2],
        &segments[3..].join("/"),
    )
}

fn shape_error(forge: Forge) -> String {
    trf!(
        "{} source must be <user>/<repo>[@<ref>][#<path>]\nHint: omit <path> for the repository root, end a directory path with `/`, and put `#` before the path when the ref contains `/`",
        "{} 来源必须写成 <user>/<repo>[@<ref>][#<path>]\n提示：仓库根目录省略 <path>，目录路径以 `/` 结尾，ref 含 `/` 时把 `#` 写在路径之前",
        forge.name()
    )
}

/// ref 只有写在 `#` 左边时才可能含 `/`，此时首尾或中间的空段一定是拼错了。
pub(crate) fn bad_ref_path(reference: &str) -> bool {
    reference.starts_with('/') || reference.ends_with('/') || reference.contains("//")
}

/// 首段长得像主机名就意味着用户把整条 URL 路径粘进来了。
///
/// GitHub 与 Gitee 的用户名都不含 `.`，所以带点即主机；`localhost` 单独判一次。
/// 以 `.` 开头的段（`.`、`..`、`.byk.yml`）不算主机，交给形状检查报错。
pub(crate) fn looks_like_host(segment: &str) -> bool {
    !segment.starts_with('.')
        && (segment.contains('.') || segment.eq_ignore_ascii_case("localhost"))
}

/// 去掉首段主机名后剩下的部分，用来拼「你是不是想写……」的提示。
pub(crate) fn rest_after_host(spec: &str) -> String {
    let mut parts = spec.splitn(2, '/');
    parts.next();
    parts.next().unwrap_or("").to_string()
}

fn host_error(forge: Forge, host: &str, rest: &str) -> String {
    let mut message = trf!(
        "{} source must not include a host: {}\nHint: write <user>/<repo>[@<ref>][#<path>] and leave the host out",
        "{} 来源不能包含主机名：{}\n提示：写成 <user>/<repo>[@<ref>][#<path>]，去掉主机名",
        forge.name(),
        host
    );
    // 至少还剩 user/repo 才值得建议；只剩一段时建议出去也还是非法形态。
    if rest.split('/').count() >= 2 {
        message.push_str(&trf!("\nDid you mean `{}`?", "\n是不是想写 `{}`？", rest));
    }
    message
}

fn split_forge_path(forge: Forge, path: &str) -> Result<(Vec<&str>, String), String> {
    let (dirs, file) = if path.is_empty() {
        (Vec::new(), ALIAS_SUFFIX.to_string())
    } else if let Some(dir) = path.strip_suffix('/') {
        let dirs = if dir.is_empty() {
            Vec::new()
        } else {
            dir.split('/').collect()
        };
        (dirs, ALIAS_SUFFIX.to_string())
    } else {
        let mut parts: Vec<&str> = path.split('/').collect();
        let last = parts.pop().unwrap_or("");
        let file = if last == ALIAS_SUFFIX {
            ALIAS_SUFFIX.to_string()
        } else {
            let stem = alias_stem(last).unwrap_or(last);
            if !validate_filename(stem) {
                return Err(invalid_stem_message(stem));
            }
            alias_file_name(stem)
        };
        (parts, file)
    };

    for segment in &dirs {
        if segment.is_empty() || *segment == "." || *segment == ".." {
            return Err(trf!(
                "Invalid {} path segment: {:?}",
                "{} 路径段无效：{:?}",
                forge.name(),
                segment
            ));
        }
    }
    Ok((dirs, file))
}

/// ref 可以含 `/`：逐段编码后用 `/` 拼回，分隔符本身不能被编码成 `%2F`。
pub(crate) fn encode_ref(reference: &str) -> String {
    reference
        .split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn encode_segment(segment: &str) -> String {
    let mut encoded = String::new();
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{:02X}", byte)),
        }
    }
    encoded
}

fn load_local(spec: &str, layout: &PathLayout) -> Result<(PathBuf, Vec<u8>), String> {
    if let Some((scope, stem)) = layout.domains().parse(spec) {
        if !validate_filename(stem) {
            return Err(invalid_stem_message(stem));
        }
        let Some(dir) = layout.root_of(&scope) else {
            return Err(trf!("Unknown domain: {}", "未知域：{}", scope.name()));
        };
        return read_source(target_path(&dir, stem));
    }

    let expanded = expand_home(spec);
    let raw = if expanded.is_relative() {
        current_dir()?.join(expanded)
    } else {
        expanded
    };
    read_source(select_raw_source(spec, raw)?)
}

fn read_source(path: PathBuf) -> Result<(PathBuf, Vec<u8>), String> {
    require_file(&path)?;
    let target = canonical(&path);
    let data = fs::read(&target).map_err(|e| {
        trf!(
            "Failed to read source {}: {}",
            "读取来源 {} 失败：{}",
            target.display(),
            e
        )
    })?;
    validate(&data, &target.display().to_string())?;
    Ok((target, data))
}

/// 裸路径的解析规则：字面优先，找不到再补 `.byk.yml`，目录则读匿名文件。
///
/// 目录形态（`.`、`..`、结尾 `/`）直接指向目录里的 `.byk.yml`；只有能构成合法
/// 别名文件名的裸名字才补后缀（`hello.txt`、带空格的路径保持字面）。裸名字先读
/// 字面文件，字面缺失才回退 `tool.byk.yml`。
fn select_raw_source(spec: &str, raw: PathBuf) -> Result<PathBuf, String> {
    let last = Path::new(spec)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");

    if is_dot_path(spec) || ends_with_separator(spec) {
        let anonymous = raw.join(ALIAS_SUFFIX);
        require_file(&anonymous)?;
        return Ok(anonymous);
    }

    if !validate_filename(last) {
        require_file(&raw)?;
        return Ok(raw);
    }

    let mut tried = Vec::with_capacity(3);

    let raw_is_dir = match probe(&raw)? {
        Some(meta) if meta.is_file() => return Ok(raw),
        Some(meta) if meta.is_dir() => true,
        Some(_) => {
            return Err(trf!(
                "Source is not a file: {}",
                "来源不是文件：{}",
                raw.display()
            ));
        }
        None => false,
    };
    tried.push(raw.clone());

    let suffixed = append_suffix(&raw, ALIAS_SUFFIX);
    match probe(&suffixed)? {
        Some(meta) if meta.is_file() => return Ok(suffixed),
        _ => tried.push(suffixed),
    }

    if raw_is_dir {
        let anonymous = raw.join(ALIAS_SUFFIX);
        match probe(&anonymous)? {
            Some(meta) if meta.is_file() => return Ok(anonymous),
            _ => tried.push(anonymous),
        }
    }

    Err(source_not_found(&tried))
}

fn require_file(path: &Path) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(trf!(
            "Source is not a file: {}",
            "来源不是文件：{}",
            path.display()
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(trf!(
            "Source not found: {}",
            "找不到来源：{}",
            path.display()
        )),
        Err(e) => Err(trf!(
            "Failed to inspect {}: {}",
            "检查 {} 失败：{}",
            path.display(),
            e
        )),
    }
}

fn probe(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(trf!(
            "Failed to inspect {}: {}",
            "检查 {} 失败：{}",
            path.display(),
            e
        )),
    }
}

fn source_not_found(tried: &[PathBuf]) -> String {
    let mut message = trf!("Source not found: {}", "找不到来源：{}", tried[0].display());
    if tried.len() > 1 {
        let rest: Vec<String> = tried[1..]
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        message.push_str(&trf!("\nAlso tried: {}", "\n还尝试了：{}", rest.join(", ")));
    }
    message
}

fn is_dot_path(spec: &str) -> bool {
    let trimmed = spec.trim_end_matches(|c: char| c == '/' || (cfg!(windows) && c == '\\'));
    trimmed == "." || trimmed == ".."
}

fn ends_with_separator(spec: &str) -> bool {
    spec.ends_with('/') || (cfg!(windows) && spec.ends_with('\\'))
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut text = path.as_os_str().to_os_string();
    text.push(suffix);
    PathBuf::from(text)
}

/// 下载通道：从设置读一次，clone / merge / tap 共用。
pub(crate) fn channel(layout: &PathLayout) -> crate::net::Channel {
    crate::net::Channel::parse(&layout.config().text("net.github").unwrap_or_default())
}

pub(crate) fn validate(data: &[u8], label: &str) -> Result<(), String> {
    match crate::utils::yaml::parse_slice(data) {
        Ok(Value::Object(_)) => Ok(()),
        Ok(Value::String(_)) => Err(trf!(
            "Source is itself a link: {}",
            "来源本身是链接：{}",
            label
        )),
        Ok(_) => Err(trf!(
            "Source must be a YAML object: {}",
            "来源必须是 YAML 对象：{}",
            label
        )),
        Err(e) => Err(trf!(
            "Failed to parse source {}: {}",
            "解析来源 {} 失败：{}",
            label,
            e
        )),
    }
}

/// 索引和普通来源共用同一次下载，但 404 的措辞与提示不同。
#[derive(Clone, Copy)]
enum FetchKind {
    Source,
    TapIndex,
}

/// 下载 `byk.tap.json`；404 时提示在仓库根目录补索引，而不是检查路径。
///
/// 与普通来源共用同一个通道：远程索引同样受 `net.github` 约束。
pub(crate) fn fetch_tap_index(url: &str, layout: &PathLayout) -> Result<Vec<u8>, String> {
    let channel = crate::builtin::file::source::channel(layout);
    fetch(url, FetchKind::TapIndex, channel)
}

/// 网络失败的下一步：直连失败提醒开镜像，镜像失败提醒回直连。
///
/// 只在"真的可能是网络问题"时给（非 404），且只对 GitHub 文件地址给——
/// 别的 host 没有镜像可换。
fn failure_hint(route: &crate::net::Route, url: &str) -> Option<&'static str> {
    if !crate::net::is_github_file(url) {
        return None;
    }
    match route {
        crate::net::Route::Direct => Some(tr!(
            "\nHint: this network cannot reach GitHub directly; retry through a mirror:\n  byk -c config set net.github ghproxy",
            "\n提示：当前网络无法直连 GitHub；可通过镜像重试：\n  byk -c config set net.github ghproxy"
        )),
        crate::net::Route::Mirrored(_) => Some(tr!(
            "\nHint: the mirror may be unreachable; go direct with:\n  byk -c config set net.github direct",
            "\n提示：镜像可能不可达；可切回直连：\n  byk -c config set net.github direct"
        )),
        // 凭证地址本来就不该换成镜像，别给一个会泄露凭证的建议
        crate::net::Route::Credentials => None,
    }
}

fn fetch(url: &str, kind: FetchKind, channel: crate::net::Channel) -> Result<Vec<u8>, String> {
    // 通道只决定这一次请求的地址；`url` 本身仍是规范上游地址，用于报错。
    let routed = channel.route(url);
    let hint = failure_hint(&routed, url);
    let target = match routed {
        crate::net::Route::Mirrored(mirrored) => mirrored,
        crate::net::Route::Credentials => {
            crate::net::note_credentials();
            url.to_string()
        }
        crate::net::Route::Direct => url.to_string(),
    };

    let output = crate::net::curl()
        .args(["-fsSL", "--", &target])
        .output()
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                tr!(
                    "Remote sources require curl\nHint: install curl and retry",
                    "远程来源需要 curl\n提示：安装 curl 后重试"
                )
                .to_string()
            } else {
                trf!("Failed to run curl: {}", "运行 curl 失败：{}", e)
            }
        })?;

    if !output.status.success() {
        let code = output.status.code().unwrap_or(-1);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let reason = stderr.trim();
        // 22 是 `-f` 下的 HTTP 错误（4xx/5xx），不能断言是 404：保留服务器原话，提示检查或稍后重试。
        let shown = crate::net::mirror::display_url(&target);
        if code == 22 {
            let mut message = match kind {
                FetchKind::Source => {
                    trf!(
                        "Remote source request failed: {}",
                        "远程来源请求失败：{}",
                        shown
                    )
                }
                FetchKind::TapIndex => {
                    trf!(
                        "Tap index request failed: {}",
                        "Tap 索引请求失败：{}",
                        shown
                    )
                }
            };
            if !reason.is_empty() {
                message.push_str(&trf!("\nServer said: {}", "\n服务器返回：{}", reason));
            }
            message.push_str(match kind {
                FetchKind::Source => tr!(
                    "\nHint: check the repository, ref, and path (a directory path must end with `/`), or retry if the server is rate-limiting or failing",
                    "\n提示：检查仓库、ref 和路径（目录路径必须以 `/` 结尾）；若服务器限流或出错，稍后重试"
                ),
                FetchKind::TapIndex => tr!(
                    "\nHint: check that byk.tap.json exists at the repository root, or retry if the server is failing",
                    "\n提示：确认仓库根目录有 byk.tap.json；若服务器出错，稍后重试"
                ),
            });
            return Err(message);
        }
        let mut message = if reason.is_empty() {
            trf!(
                "curl failed (exit {}) for {}",
                "curl 失败（退出码 {}）：{}",
                code,
                shown
            )
        } else {
            trf!(
                "curl failed (exit {}) for {}: {}",
                "curl 失败（退出码 {}）：{}：{}",
                code,
                shown,
                reason
            )
        };
        if let Some(hint) = hint {
            message.push_str(hint);
        }
        return Err(message);
    }

    Ok(output.stdout)
}

fn current_dir() -> Result<PathBuf, String> {
    std::env::current_dir().map_err(|e| {
        trf!(
            "Failed to resolve current directory: {}",
            "解析当前目录失败：{}",
            e
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(
            temp.path().to_path_buf(),
            temp.path().join(".byk").join("alias"),
        )
    }

    fn object_file(dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, r#"{"cmd": "echo hi"}"#).unwrap();
        path
    }

    fn spec(path: &Path) -> String {
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn resolves_object_path() {
        let temp = tempfile::tempdir().unwrap();
        let target = object_file(temp.path(), "tool.byk.yml");

        let resolved = resolve(&spec(&target), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn resolves_alias_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let target = object_file(&layout.alias_dir(), "tool.byk.yml");

        let resolved = resolve("alias@tool", &layout).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn resolves_bare_name_with_alias_suffix() {
        let temp = tempfile::tempdir().unwrap();
        let target = object_file(temp.path(), "tool.byk.yml");

        let resolved = resolve(&spec(&temp.path().join("tool")), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn ignores_the_yaml_extension() {
        let temp = tempfile::tempdir().unwrap();
        object_file(temp.path(), "tool.byk.yaml");

        let err = resolve(&spec(&temp.path().join("tool")), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source not found:"), "{err}");
    }

    #[test]
    fn prefers_the_literal_file_over_its_alias_sibling() {
        let temp = tempfile::tempdir().unwrap();
        object_file(temp.path(), "tool.byk.yml");
        let literal = temp.path().join("tool");
        fs::write(&literal, r#"{"cmd": "echo literal"}"#).unwrap();

        let resolved = resolve(&spec(&literal), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&literal));
    }

    #[test]
    fn explicit_alias_sibling_stays_reachable() {
        let temp = tempfile::tempdir().unwrap();
        let target = object_file(temp.path(), "tool.byk.yml");
        fs::write(temp.path().join("tool"), r#"{"cmd": "echo literal"}"#).unwrap();

        let resolved = resolve(&spec(&target), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn falls_back_to_a_literal_file() {
        let temp = tempfile::tempdir().unwrap();
        let literal = temp.path().join("tool");
        fs::write(&literal, r#"{"cmd": "echo literal"}"#).unwrap();

        let resolved = resolve(&spec(&literal), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&literal));
    }

    #[test]
    fn keeps_other_extensions_literal() {
        let temp = tempfile::tempdir().unwrap();
        let literal = temp.path().join("config.json");
        fs::write(&literal, r#"{"cmd": "echo hi"}"#).unwrap();

        let resolved = resolve(&spec(&literal), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&literal));
    }

    #[test]
    fn never_appends_the_suffix_to_other_extensions() {
        let temp = tempfile::tempdir().unwrap();
        object_file(temp.path(), "hello.txt.byk.yml");

        let err = resolve(&spec(&temp.path().join("hello.txt")), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source not found:"), "{err}");
        assert!(!err.contains("hello.txt.byk.yml"), "{err}");
    }

    #[test]
    fn keeps_hidden_names_literal() {
        let temp = tempfile::tempdir().unwrap();
        let literal = temp.path().join(".hidden");
        fs::write(&literal, r#"{"cmd": "echo hi"}"#).unwrap();

        let resolved = resolve(&spec(&literal), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&literal));
    }

    #[test]
    fn resolves_a_trailing_slash_to_the_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("proj");
        let target = object_file(&dir, ".byk.yml");
        let slashed = format!("{}/", dir.display());

        let resolved = resolve(&slashed, &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn resolves_dot_to_the_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let target = object_file(temp.path(), ".byk.yml");

        let resolved = select_raw_source(".", temp.path().to_path_buf()).unwrap();

        assert_eq!(resolved, temp.path().join(".byk.yml"));
        assert_eq!(resolved, target);
    }

    #[test]
    fn resolves_a_directory_name_to_its_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("proj");
        let target = object_file(&dir, ".byk.yml");

        let resolved = resolve(&spec(&dir), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn prefers_the_suffixed_file_over_a_directory_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("proj");
        object_file(&dir, ".byk.yml");
        let target = object_file(temp.path(), "proj.byk.yml");

        let resolved = resolve(&spec(&dir), &layout(&temp)).unwrap();

        assert_eq!(resolved, canonical(&target));
    }

    #[test]
    fn missing_bare_name_lists_every_candidate() {
        let temp = tempfile::tempdir().unwrap();
        let bare = temp.path().join("tool");

        let err = resolve(&spec(&bare), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source not found:"), "{err}");
        assert!(err.contains("tool.byk.yml"), "{err}");
        assert!(err.contains("Also tried:"), "{err}");
        assert!(err.contains("tool"), "{err}");
    }

    #[test]
    fn explicit_byk_json_directory_is_not_a_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("dir.byk.yml");
        fs::create_dir_all(&dir).unwrap();

        let err = resolve(&spec(&dir), &layout(&temp)).unwrap_err();

        assert_eq!(err, format!("Source is not a file: {}", dir.display()));
    }

    #[test]
    fn classifies_dot_paths_and_separators() {
        assert!(is_dot_path("."));
        assert!(is_dot_path("./"));
        assert!(is_dot_path(".."));
        assert!(is_dot_path("../"));
        assert!(!is_dot_path("..x"));
        assert!(ends_with_separator("a/b/"));
        assert!(!ends_with_separator("a/b"));
        // 只有能构成合法别名文件名的裸名字才补 `.byk.yml`
        assert!(validate_filename("tool"));
        assert!(validate_filename("发布"));
        assert!(!validate_filename("tool.txt"));
        assert!(!validate_filename(".hidden"));
        assert!(!validate_filename("my tool"));
    }

    #[test]
    fn rejects_empty() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(resolve("", &layout(&temp)).unwrap_err(), "Source is empty");
    }

    #[test]
    fn rejects_missing() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing.byk.yml");

        let err = resolve(&spec(&missing), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source not found:"));
    }

    #[test]
    fn rejects_directory() {
        let temp = tempfile::tempdir().unwrap();

        let err = resolve(&spec(temp.path()), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source is not a file:"));
    }

    #[test]
    fn rejects_invalid_json() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("bad.byk.yml");
        fs::write(&path, "{not json").unwrap();

        let err = resolve(&spec(&path), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Failed to parse source"));
    }

    #[test]
    fn rejects_link_source() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("chain.byk.yml");
        fs::write(&path, r#""other.byk.yml""#).unwrap();

        let err = resolve(&spec(&path), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source is itself a link:"));
    }

    #[test]
    fn rejects_non_object() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("scalar.byk.yml");
        fs::write(&path, "42").unwrap();

        let err = resolve(&spec(&path), &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Source must be a YAML object:"));
    }

    #[test]
    fn rejects_url_for_link_targets() {
        let temp = tempfile::tempdir().unwrap();

        let err = resolve("https://example.com/tool.byk.yml", &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Remote source is not supported here:"));
        assert!(err.contains("use `byk -c file <file> clone <url>` for URLs"));

        // 前缀来源同样是远程，链接只接本地文件
        let err = resolve("github:aaa/bb", &layout(&temp)).unwrap_err();
        assert!(err.starts_with("Remote source is not supported here:"));
        assert!(err.contains("use `byk -c file <file> clone <url>` for URLs"));
    }

    #[test]
    fn rejects_unsupported_scheme() {
        let temp = tempfile::tempdir().unwrap();

        let err = load("ftp://example.com/tool.byk.yml", &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Unsupported source scheme:"));
        assert!(err.contains("only http and https"));
    }

    #[test]
    fn forge_url_maps_shorthand() {
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb@v1").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/v1/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb/sss").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/sss.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb/").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb/sss/xxx").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/sss/xxx.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb@v1/sss").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/v1/sss.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb@abc123/").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/abc123/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb/sss/xxx.byk.yml").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/sss/xxx.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb/sss/").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/sss/.byk.yml"
        );
    }

    #[test]
    fn forge_url_hash_separates_the_path_from_a_slashed_ref() {
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb@feature/x#sss").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/feature/x/sss.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb@feature/x#dir/sss/").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/feature/x/dir/sss/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb#sss").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/sss.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Github, "aaa/bb@v1#").unwrap(),
            "https://raw.githubusercontent.com/aaa/bb/v1/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Gitee, "aaa/bb@feature/x#sss").unwrap(),
            "https://gitee.com/aaa/bb/raw/feature/x/sss.byk.yml"
        );
    }

    #[test]
    fn forge_url_rejects_a_path_left_of_the_hash() {
        for spec in [
            "aaa/bb/sss#xxx",
            "aaa/bb@/x#sss",
            "aaa/bb@v1/#sss",
            "aaa/bb@a//b#sss",
        ] {
            assert!(forge_url(Forge::Github, spec).is_err(), "{spec}");
        }
    }

    #[test]
    fn forge_url_maps_gitee() {
        assert_eq!(
            forge_url(Forge::Gitee, "aaa/bb").unwrap(),
            "https://gitee.com/aaa/bb/raw/HEAD/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Gitee, "aaa/bb/sss").unwrap(),
            "https://gitee.com/aaa/bb/raw/HEAD/sss.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Gitee, "aaa/bb@v1/").unwrap(),
            "https://gitee.com/aaa/bb/raw/v1/.byk.yml"
        );
        assert_eq!(
            forge_url(Forge::Gitee, "aaa/bb/dir/xxx").unwrap(),
            "https://gitee.com/aaa/bb/raw/HEAD/dir/xxx.byk.yml"
        );
    }

    #[test]
    fn parses_only_the_two_platform_prefixes() {
        assert_eq!(Forge::parse("github"), Some(Forge::Github));
        assert_eq!(Forge::parse("gitee"), Some(Forge::Gitee));
        // 传输通道由配置决定，来源里只有平台前缀
        for gone in ["jsdelivr", "ghproxy", "raw"] {
            assert_eq!(Forge::parse(gone), None, "{gone}");
        }
    }

    #[test]
    fn splits_prefixes_only_for_prefix_shaped_words() {
        assert_eq!(split_prefix("github:a/b/c"), Some(("github", "a/b/c")));
        assert_eq!(split_prefix("gitee:a/b@v1"), Some(("gitee", "a/b@v1")));
        // 盘符、URL、以及名字里带冒号的普通路径都不算前缀
        assert_eq!(split_prefix("C:/x"), None);
        assert_eq!(split_prefix("c:relative"), None);
        assert_eq!(split_prefix("a//b"), None);
        assert_eq!(split_prefix("https://e.com/x"), None);
        assert_eq!(split_prefix("./notes:2024"), None);
        assert_eq!(split_prefix("github:"), None);
        assert_eq!(split_prefix(":a/b"), None);
    }

    #[test]
    fn rejects_an_unknown_prefix() {
        let err = classify("githb:a/b").unwrap_err();
        assert!(err.starts_with("Unknown source prefix: githb:"), "{err}");
        assert!(err.contains("github, gitee"), "两个前缀都要列出来：{err}");
        assert!(!err.contains("ghproxy"), "通道不再是前缀：{err}");
    }

    #[test]
    fn prefixed_sources_build_canonical_urls() {
        let build = |spec: &str| {
            let SourceKind::Forge(forge, body) = classify(spec).unwrap() else {
                panic!("expected a prefixed source: {spec}");
            };
            forge_url(forge, body).unwrap()
        };

        assert_eq!(
            build("github:aaa/bb"),
            "https://raw.githubusercontent.com/aaa/bb/HEAD/.byk.yml"
        );
        assert_eq!(
            build("gitee:aaa/bb@v1/x"),
            "https://gitee.com/aaa/bb/raw/v1/x.byk.yml"
        );
    }

    #[test]
    fn forge_url_encodes_segments() {
        assert_eq!(
            forge_url(Forge::Github, "aa a/bb@v 1/dir name/xy").unwrap(),
            "https://raw.githubusercontent.com/aa%20a/bb/v%201/dir%20name/xy.byk.yml"
        );
    }

    #[test]
    fn forge_url_rejects_bad_shape() {
        // 两段现在是合法的（仓库根），剩下的都是真的形状错误
        for spec in ["", ".byk.yml", "aaa", "aaa/bb@/sss", "aaa/bb/../sss"] {
            assert!(forge_url(Forge::Github, spec).is_err(), "{spec}");
        }
        assert!(forge_url(Forge::Github, "aaa//sss").is_err());
        assert!(forge_url(Forge::Github, "aaa/bb/sss//xxx").is_err());
    }

    #[test]
    fn forge_url_rejects_a_host_prefix() {
        let err = forge_url(Forge::Github, "github.com/aaa/bb").unwrap_err();
        assert!(err.contains("must not include a host"), "{err}");
        assert!(err.contains("Did you mean `aaa/bb`?"), "{err}");

        let err = forge_url(Forge::Github, "www.github.com/aaa/bb/sss").unwrap_err();
        assert!(err.contains("Did you mean `aaa/bb/sss`?"), "{err}");

        // 去掉主机后不到两段，就只能报形状错，别建议一个同样非法的写法
        let err = forge_url(Forge::Github, "github.com/aaa").unwrap_err();
        assert!(err.contains("must not include a host"), "{err}");
        assert!(!err.contains("Did you mean"), "{err}");
    }

    #[test]
    fn rejects_invalid_name() {
        let temp = tempfile::tempdir().unwrap();

        let err = resolve("alias@a/b", &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Invalid file name:"));
    }
}
