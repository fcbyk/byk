//! `add`：把本地或远程资源登记为当前文件的一个别名。
//!
//! v1 只有 `add script`：脚本会复制（本地）或下载（http/https）到依赖目录的
//! `add/<key>/`，同时登记一条 `$deps.files`（`owner` 指向新别名），后续
//! `deps install` 与 `remove` 都按这份声明和清单工作。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::deps::apply::{npm_package_name, pip_package_name};
use crate::deps::spec::{is_windows_reserved, last_segment, normalize_url};
use crate::deps::types::path_to_slash;
use crate::filecmd::source::{Forge, fetch_script, forge_script_url};
use crate::filecmd::spec::add_subcommand_names;
use crate::model::{PathLayout, Scope};
use crate::net::mirror::{carries_credentials, display_url};
use crate::resolve::{DEPS_DIR_VAR, PYTHON_VAR, validate_filename};
use crate::utils::path::{canonical, expand_home};

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(PathBuf, String), String> {
    imp::apply(scope, stem, parse_args(args)?, layout)
}

#[derive(Debug, PartialEq, Eq)]
struct AddArgs {
    script: String,
    key: Option<String>,
    description: Option<String>,
}

fn parse_args(args: &[String]) -> Result<AddArgs, String> {
    match args.first().map(String::as_str) {
        None => Err(format!(
            "add requires a subcommand\nAvailable: {}",
            add_subcommand_names().collect::<Vec<_>>().join(", ")
        )),
        Some("script") => parse_script(&args[1..]),
        Some(other) => Err(format!(
            "Unknown add command: {other:?}\nAvailable: {}",
            add_subcommand_names().collect::<Vec<_>>().join(", ")
        )),
    }
}

fn parse_script(args: &[String]) -> Result<AddArgs, String> {
    let mut script = None;
    let mut key = None;
    let mut description = None;
    let mut rest = args.iter();

    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--as" => set_text(&mut key, "--as", next_value(&mut rest, "--as")?)?,
            "--desc" => set_text(&mut description, "--desc", next_value(&mut rest, "--desc")?)?,
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("Unknown option: {other}"));
            }
            other => {
                if script.replace(other.to_string()).is_some() {
                    return Err("add script takes exactly one source".to_string());
                }
            }
        }
    }

    let script = script
        .ok_or_else(|| "add script requires a .py, .js, .mjs or .cjs file or URL".to_string())?;
    Ok(AddArgs {
        script,
        key,
        description,
    })
}

fn next_value<'a>(rest: &mut std::slice::Iter<'a, String>, flag: &str) -> Result<&'a str, String> {
    rest.next()
        .map(String::as_str)
        .ok_or_else(|| format!("Option {flag} requires a value"))
}

fn set_text(slot: &mut Option<String>, flag: &str, value: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("Duplicate option: {flag}"));
    }
    if value.is_empty() {
        return Err(format!("Option {flag} requires a non-empty value"));
    }
    *slot = Some(value.to_string());
    Ok(())
}

/// 脚本来源：本地文件，或 http(s) 远程地址。
#[derive(Debug)]
enum ScriptSource {
    Local(PathBuf),
    Remote(String),
}

/// 脚本类型决定执行命令与注释语法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScriptKind {
    Python,
    Node,
}

impl ScriptKind {
    fn from_extension(ext: &str) -> Option<Self> {
        if ext.eq_ignore_ascii_case("py") {
            Some(Self::Python)
        } else if ["js", "mjs", "cjs"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
        {
            Some(Self::Node)
        } else {
            None
        }
    }

    fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|ext| ext.to_str())
            .and_then(Self::from_extension)
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::from_path(Path::new(name))
    }
}

/// 本地来源只接受 `.py` / `.js` / `.mjs` / `.cjs` 文件并提供规范绝对路径；
/// 远程来源只接受 http(s) URL。
///
/// 含 `{` / `}` 的来源会被执行期的占位符扫描当成模板，必须在落盘前拒绝。
fn resolve_script(raw: &str) -> Result<ScriptSource, String> {
    if let Some((scheme, _)) = raw.split_once("://") {
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(format!(
                "Unsupported script source scheme: {scheme}\nHint: only http and https URLs are supported"
            ));
        }
        return resolve_remote(raw);
    }
    if let Some((head, rest)) = raw.split_once(':')
        && let Some(forge) = Forge::parse(head)
        && !rest.starts_with("//")
    {
        return resolve_remote(&forge_script_url(forge, rest)?);
    }
    if let Some((scheme, rest)) = raw.split_once(':')
        && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && !rest.starts_with("//")
    {
        return Err(format!(
            "Remote script URL must contain \"//\" after the scheme: {raw}\nHint: write https://host/path.py"
        ));
    }

    let raw = expand_home(raw);
    let path = if raw.is_absolute() {
        raw
    } else {
        std::env::current_dir()
            .map_err(|e| format!("Cannot read the current directory: {e}"))?
            .join(raw)
    };

    if !path.is_file() {
        return Err(format!("Script not found: {}", path.display()));
    }
    if ScriptKind::from_path(&path).is_none() {
        return Err(format!(
            "Not a Python or Node.js script (expected a .py, .js, .mjs or .cjs file): {}",
            path.display()
        ));
    }

    let path = canonical(&path);
    let text = path
        .to_str()
        .ok_or_else(|| format!("Script path is not valid UTF-8: {}", path.display()))?;
    if text.contains('{') || text.contains('}') {
        return Err(format!(
            "Script path contains a brace, which byk treats as placeholder syntax: {text}\nHint: move the script to a path without braces"
        ));
    }
    Ok(ScriptSource::Local(path))
}

/// 远程来源不落盘 URL 里的凭证：`src` 会进文档，query 与 userinfo 都可能泄密。
fn resolve_remote(raw: &str) -> Result<ScriptSource, String> {
    if raw.contains('{') || raw.contains('}') {
        return Err(format!(
            "Script URL contains a brace, which byk treats as placeholder syntax: {}\nHint: use a URL without braces",
            display_url(raw)
        ));
    }
    if carries_credentials(raw) {
        return Err(format!(
            "Remote script URL must not carry credentials or a query string: {}\nHint: download the script and add the local file instead",
            display_url(raw)
        ));
    }

    let url = normalize_url(raw);
    let name = last_segment(&url)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| {
            format!(
                "Cannot derive a script name from {}\nHint: use a URL whose last path segment ends with .py, .js, .mjs or .cjs",
                display_url(&url)
            )
        })?;
    if ScriptKind::from_name(name).is_none() {
        return Err(format!(
            "Not a Python or Node.js script (expected a .py, .js, .mjs or .cjs URL): {}",
            display_url(&url)
        ));
    }
    Ok(ScriptSource::Remote(url))
}

fn derive_key(name: &str) -> Result<String, String> {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    if stem.is_empty() || stem.starts_with('-') || !validate_filename(stem) {
        return Err(format!(
            "Cannot derive an alias key from {name}\nHint: pass --as <key>; keys allow letters, digits, '-' and '_'"
        ));
    }
    Ok(stem.to_string())
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.starts_with('-') || !validate_filename(key) {
        return Err(format!(
            "Invalid alias key: {key:?}\nHint: keys allow letters, digits, '-' and '_'"
        ));
    }
    // key 会成为依赖目录的目录名，Windows 保留设备名建不出目录
    if is_windows_reserved(key) {
        return Err(format!(
            "Invalid alias key: {key:?}\nHint: keys cannot be Windows reserved device names (CON, NUL, COM1, ...)"
        ));
    }
    Ok(())
}

fn script_name(source: &ScriptSource) -> Result<String, String> {
    match source {
        ScriptSource::Local(path) => path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .ok_or_else(|| format!("Script file name is not valid UTF-8: {}", path.display())),
        ScriptSource::Remote(url) => last_segment(url)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("Cannot derive a script name from {url}")),
    }
}

fn source_value(source: &ScriptSource) -> String {
    match source {
        ScriptSource::Local(path) => path_to_slash(path),
        ScriptSource::Remote(url) => url.clone(),
    }
}

fn load_script(source: &ScriptSource, layout: &PathLayout) -> Result<Vec<u8>, String> {
    match source {
        ScriptSource::Local(path) => {
            std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))
        }
        ScriptSource::Remote(url) => fetch_script(url, layout),
    }
}

/// 脚本头部的 `byk-alias` 块。
#[derive(Debug, Default, PartialEq, Eq)]
struct ScriptMeta {
    name: Option<String>,
    desc: Option<String>,
    pip: Vec<String>,
    npm: Vec<String>,
}

/// 只认 `name` / `desc` / `pip` / `npm` 四个字段，双引号字符串与字符串数组。
///
/// Python 用 `#` 行注释；Node 用块注释，也接受 `//`、JSDoc 的 `*` 前缀与行首 `#`。
fn parse_script_meta(source: &str, kind: ScriptKind) -> Result<Option<ScriptMeta>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut block: Option<Vec<(usize, String)>> = None;
    let mut parsed = None;

    for (index, raw) in source.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim_end_matches('\r');
        let content = match kind {
            ScriptKind::Python => {
                let Some(comment) = line.trim_start().strip_prefix('#') else {
                    if block.is_some() {
                        return Err(format!(
                            "line {line_no}: lines inside a byk-alias block must start with '#'"
                        ));
                    }
                    continue;
                };
                comment.strip_prefix(' ').unwrap_or(comment).to_string()
            }
            ScriptKind::Node => {
                let trimmed = line.trim();
                let comment_like = trimmed.starts_with("//")
                    || trimmed.starts_with("/*")
                    || trimmed.starts_with('*')
                    || trimmed.starts_with('#');
                if block.is_none() && !comment_like {
                    continue;
                }
                strip_js_comment(line)
            }
        };
        let marker = content.trim();

        if marker == "/// byk-alias" {
            if block.is_some() {
                return Err(format!("line {line_no}: nested byk-alias block"));
            }
            if parsed.is_some() {
                return Err(format!("line {line_no}: multiple byk-alias blocks"));
            }
            block = Some(Vec::new());
            continue;
        }
        if marker == "///" {
            if let Some(lines) = block.take() {
                parsed = Some(parse_meta_lines(&lines)?);
            }
            continue;
        }
        if let Some(lines) = block.as_mut() {
            lines.push((line_no, content));
        }
    }

    if block.is_some() {
        return Err("Unclosed byk-alias block: add a \"///\" line".to_string());
    }
    Ok(parsed)
}

/// 去掉 JavaScript 注释的装饰：`//`、`/*`、`*/`、行首 `*` 与 `#`。
///
/// `///` 开头的行保持原样，它本身就是 byk-alias 的标记。
fn strip_js_comment(line: &str) -> String {
    let mut text = line.trim();
    if !text.starts_with("///")
        && let Some(rest) = text.strip_prefix("//")
    {
        text = rest.trim_start();
    }
    if let Some(rest) = text.strip_prefix("/*") {
        text = rest.trim_start();
    }
    if let Some(rest) = text.strip_suffix("*/") {
        text = rest.trim_end();
    }
    text.trim_start_matches(|c: char| c == '*' || c == '#')
        .trim_start()
        .to_string()
}

fn parse_meta_lines(lines: &[(usize, String)]) -> Result<ScriptMeta, String> {
    let mut meta = ScriptMeta::default();
    let mut seen = HashSet::new();

    for (line_no, content) in lines {
        let content = content.trim();
        if content.is_empty() {
            continue;
        }
        let (key, value) = content
            .split_once('=')
            .ok_or_else(|| format!("line {line_no}: expected `key = value` inside byk-alias"))?;
        let key = key.trim();
        let value = value.trim();
        if !seen.insert(key.to_string()) {
            return Err(format!("line {line_no}: duplicate byk-alias field {key:?}"));
        }
        match key {
            "name" => meta.name = Some(parse_quoted(value, *line_no)?),
            "desc" => meta.desc = Some(parse_quoted(value, *line_no)?),
            "pip" => meta.pip = parse_string_array(value, *line_no, "pip")?,
            "npm" => meta.npm = parse_string_array(value, *line_no, "npm")?,
            other => {
                return Err(format!(
                    "line {line_no}: unknown byk-alias field {other:?}; expected \"name\", \"desc\", \"pip\" or \"npm\""
                ));
            }
        }
    }
    Ok(meta)
}

fn parse_quoted(value: &str, line_no: usize) -> Result<String, String> {
    let inner = value
        .strip_prefix('"')
        .ok_or_else(|| format!("line {line_no}: expected a double-quoted string"))?;
    let mut out = String::new();
    let mut chars = inner.chars();

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if chars.next().is_some() {
                    return Err(format!(
                        "line {line_no}: unexpected characters after string"
                    ));
                }
                return Ok(out);
            }
            '\\' => {
                let escaped = chars
                    .next()
                    .ok_or_else(|| format!("line {line_no}: unfinished escape"))?;
                match escaped {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            hex.push(
                                chars.next().ok_or_else(|| {
                                    format!("line {line_no}: incomplete \\u escape")
                                })?,
                            );
                        }
                        let code = u32::from_str_radix(&hex, 16)
                            .map_err(|_| format!("line {line_no}: invalid \\u escape"))?;
                        let value = char::from_u32(code)
                            .ok_or_else(|| format!("line {line_no}: invalid \\u escape"))?;
                        out.push(value);
                    }
                    other => {
                        return Err(format!("line {line_no}: unsupported escape \\{other}"));
                    }
                }
            }
            other => out.push(other),
        }
    }
    Err(format!("line {line_no}: unterminated string"))
}

fn parse_string_array(value: &str, line_no: usize, field: &str) -> Result<Vec<String>, String> {
    let inner = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| format!("line {line_no}: expected an array of strings"))?;

    let mut segments = Vec::new();
    let mut buf = String::new();
    let mut in_string = false;
    let mut escaped = false;

    for ch in inner.chars() {
        if in_string {
            buf.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
            buf.push(ch);
        } else if ch == ',' {
            segments.push(buf.trim().to_string());
            buf.clear();
        } else {
            buf.push(ch);
        }
    }

    if in_string {
        return Err(format!(
            "line {line_no}: unterminated string in {field} array"
        ));
    }
    if !buf.trim().is_empty() {
        segments.push(buf.trim().to_string());
    }

    let mut items = Vec::with_capacity(segments.len());
    for segment in segments {
        let spec = parse_quoted(&segment, line_no)?;
        if spec.trim().is_empty() {
            return Err(format!("line {line_no}: {field} entries must not be empty"));
        }
        items.push(spec);
    }
    Ok(items)
}

fn is_direct_reference(spec: &str) -> bool {
    let spec = spec.trim();
    spec.starts_with('-')
        || spec.contains("://")
        || spec.starts_with("git+")
        || spec.starts_with("file:")
        || spec.starts_with('.')
        || spec.starts_with('/')
        || spec.starts_with('~')
        || spec.contains(" @ ")
        || spec.contains(":\\")
}

fn pip_conflict_key(spec: &str) -> Option<String> {
    if is_direct_reference(spec) {
        return None;
    }
    let name = pip_package_name(spec);
    (!name.is_empty()).then_some(name)
}

/// 合并注释里的 `pip`：返回写进 `$deps.pip` 的完整列表，以及本次要安装的列表。
///
/// 同名但 requirement 字符串不同视为冲突；直接引用（URL / 路径）只按整串去重。
fn merge_pip(
    existing: &[String],
    incoming: &[String],
) -> Result<(Vec<String>, Vec<String>), String> {
    let mut to_install: Vec<String> = Vec::new();
    for spec in incoming {
        let spec = spec.trim();
        if spec.is_empty() {
            return Err("\"pip\" entries must not be empty".to_string());
        }
        if !to_install.iter().any(|have| have == spec) {
            to_install.push(spec.to_string());
        }
    }

    let mut seen: HashMap<String, String> = HashMap::new();
    for spec in &to_install {
        let Some(name) = pip_conflict_key(spec) else {
            continue;
        };
        if let Some(previous) = seen.insert(name.clone(), spec.clone())
            && previous != *spec
        {
            return Err(format!(
                "pip conflict in the script: \"{previous}\" and \"{spec}\" name the same package"
            ));
        }
        for old in existing {
            let old = old.trim();
            if old == spec {
                continue;
            }
            if pip_conflict_key(old).as_deref() == Some(name.as_str()) {
                return Err(format!(
                    "pip conflict: $deps.pip already has \"{old}\", but the script declares \"{spec}\"\nHint: keep one requirement for that package"
                ));
            }
        }
    }

    let mut merged = existing.to_vec();
    for spec in &to_install {
        if !merged.iter().any(|have| have == spec) {
            merged.push(spec.clone());
        }
    }
    Ok((merged, to_install))
}

fn existing_pip(object: &Map<String, Value>) -> Result<Vec<String>, String> {
    let Some(deps) = object.get("$deps") else {
        return Ok(Vec::new());
    };
    let deps = deps
        .as_object()
        .ok_or_else(|| "\"$deps\" must be an object".to_string())?;
    let Some(pip) = deps.get("pip") else {
        return Ok(Vec::new());
    };
    let pip = pip
        .as_array()
        .ok_or_else(|| "\"$deps.pip\" must be an array of strings".to_string())?;

    let mut out = Vec::with_capacity(pip.len());
    for (index, item) in pip.iter().enumerate() {
        let spec = item
            .as_str()
            .ok_or_else(|| format!("\"$deps.pip[{index}]\" must be a string"))?;
        if spec.trim().is_empty() {
            return Err(format!("\"$deps.pip[{index}]\" must not be empty"));
        }
        out.push(spec.to_string());
    }
    Ok(out)
}

fn set_pip(object: &mut Map<String, Value>, pip: &[String]) -> Result<(), String> {
    let deps = object
        .get_mut("$deps")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "\"$deps\" must be an object".to_string())?;
    deps.insert(
        "pip".to_string(),
        Value::Array(pip.iter().cloned().map(Value::String).collect()),
    );
    Ok(())
}

/// npm 的直接引用（URL / 路径）没有稳定的包名，只按整串去重。
fn npm_direct_reference(spec: &str) -> bool {
    let spec = spec.trim();
    spec.starts_with('-')
        || spec.contains("://")
        || spec.starts_with("git+")
        || spec.starts_with("file:")
        || spec.starts_with('.')
        || spec.starts_with('/')
        || spec.starts_with('~')
        || spec.contains(" @ ")
        || spec.contains(":\\")
}

fn npm_conflict_key(spec: &str) -> Option<String> {
    if npm_direct_reference(spec) {
        return None;
    }
    let name = npm_package_name(spec);
    (!name.is_empty()).then_some(name)
}

/// 合并注释里的 `npm`：返回写进 `$deps.npm` 的完整列表，以及本次要安装的列表。
///
/// 同名但 spec 不同视为冲突；直接引用（URL / 路径）只按整串去重。
fn merge_npm(
    existing: &[String],
    incoming: &[String],
) -> Result<(Vec<String>, Vec<String>), String> {
    let mut to_install: Vec<String> = Vec::new();
    for spec in incoming {
        let spec = spec.trim();
        if spec.is_empty() {
            return Err("\"npm\" entries must not be empty".to_string());
        }
        if !to_install.iter().any(|have| have == spec) {
            to_install.push(spec.to_string());
        }
    }

    let mut seen: HashMap<String, String> = HashMap::new();
    for spec in &to_install {
        let Some(name) = npm_conflict_key(spec) else {
            continue;
        };
        if let Some(previous) = seen.insert(name.clone(), spec.clone())
            && previous != *spec
        {
            return Err(format!(
                "npm conflict in the script: \"{previous}\" and \"{spec}\" name the same package"
            ));
        }
        for old in existing {
            let old = old.trim();
            if old == spec {
                continue;
            }
            if npm_conflict_key(old).as_deref() == Some(name.as_str()) {
                return Err(format!(
                    "npm conflict: $deps.npm already has \"{old}\", but the script declares \"{spec}\"\nHint: keep one spec for that package"
                ));
            }
        }
    }

    let mut merged = existing.to_vec();
    for spec in &to_install {
        if !merged.iter().any(|have| have == spec) {
            merged.push(spec.clone());
        }
    }
    Ok((merged, to_install))
}

fn existing_npm(object: &Map<String, Value>) -> Result<Vec<String>, String> {
    let Some(deps) = object.get("$deps") else {
        return Ok(Vec::new());
    };
    let deps = deps
        .as_object()
        .ok_or_else(|| "\"$deps\" must be an object".to_string())?;
    let Some(npm) = deps.get("npm") else {
        return Ok(Vec::new());
    };
    let npm = npm
        .as_array()
        .ok_or_else(|| "\"$deps.npm\" must be an array of strings".to_string())?;

    let mut out = Vec::with_capacity(npm.len());
    for (index, item) in npm.iter().enumerate() {
        let spec = item
            .as_str()
            .ok_or_else(|| format!("\"$deps.npm[{index}]\" must be a string"))?;
        if spec.trim().is_empty() {
            return Err(format!("\"$deps.npm[{index}]\" must not be empty"));
        }
        out.push(spec.to_string());
    }
    Ok(out)
}

fn set_npm(object: &mut Map<String, Value>, npm: &[String]) -> Result<(), String> {
    let deps = object
        .get_mut("$deps")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "\"$deps\" must be an object".to_string())?;
    deps.insert(
        "npm".to_string(),
        Value::Array(npm.iter().cloned().map(Value::String).collect()),
    );
    Ok(())
}

/// `add` 写进 `$deps.files` 的条目；`src` 一律用 `/` 分隔，`owner` 指向新别名。
fn dep_entry(src: &str, key: &str, name: &str) -> Value {
    json!({
        "src": src,
        "to": format!("add/{key}"),
        "name": name,
        "owner": key,
    })
}

/// 把条目追加到 `$deps.files`；`$deps` 缺失时新建，结构不对则拒绝。
fn insert_dep(
    object: &mut Map<String, Value>,
    entry: Value,
    dest: &[String],
) -> Result<(), String> {
    let deps = object
        .entry("$deps".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(deps) = deps.as_object_mut() else {
        return Err("\"$deps\" must be an object".to_string());
    };
    let files = deps
        .entry("files".to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(files) = files.as_array_mut() else {
        return Err("\"$deps.files\" must be an array".to_string());
    };

    ensure_no_conflict(files, dest)?;
    files.push(entry);
    Ok(())
}

/// 新落点与已有条目的落点不得相等或互为祖先。
///
/// 只是写盘前的粗筛：字符串条目按 `src` 末段推导，带变量的值按原文比较；
/// 展开后才成立的冲突仍由 `deps status` / `--check` 发现。
fn ensure_no_conflict(files: &[Value], dest: &[String]) -> Result<(), String> {
    for (index, item) in files.iter().enumerate() {
        let Some(other) = entry_dest(item) else {
            continue;
        };
        if nested(dest, &other) {
            return Err(format!(
                "Conflicting $deps entry: files[{index}] already targets \"{}\"",
                other.join("/")
            ));
        }
    }
    Ok(())
}

fn entry_dest(item: &Value) -> Option<Vec<String>> {
    match item {
        Value::String(src) => Some(vec![final_segment(src)?.to_string()]),
        Value::Object(fields) => {
            let name = match fields.get("name").and_then(Value::as_str) {
                Some(name) => name.to_string(),
                None => final_segment(fields.get("src")?.as_str()?)?.to_string(),
            };
            let mut dest: Vec<String> = fields
                .get("to")
                .and_then(Value::as_str)
                .map(|to| {
                    to.trim_end_matches('/')
                        .split('/')
                        .filter(|segment| !segment.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            dest.push(name);
            Some(dest)
        }
        _ => None,
    }
}

fn final_segment(src: &str) -> Option<&str> {
    src.rsplit('/').next().filter(|segment| !segment.is_empty())
}

fn nested(a: &[String], b: &[String]) -> bool {
    a == b || a.starts_with(b) || b.starts_with(a)
}

fn command_for(kind: ScriptKind, key: &str, name: &str) -> String {
    let path = format!("${{{DEPS_DIR_VAR}}}/add/{key}/{name}");
    let runner = match kind {
        ScriptKind::Python => format!("${{{PYTHON_VAR}}}"),
        ScriptKind::Node => "node".to_string(),
    };
    format!(
        "{runner} {} ${{...args}}",
        crate::execution::quote::quote(&path)
    )
}

mod imp {
    use std::path::PathBuf;

    use serde_json::{Map, Value, json};

    use crate::deps::apply as deps_apply;
    use crate::deps::parse_deps;
    use crate::filecmd::io::edit;
    use crate::model::{Mode, PathLayout, Scope, build_file_key};
    use crate::resolve::{DEPS_PIP_BIN_VAR, deps_identity};

    use super::{
        AddArgs, ScriptKind, command_for, dep_entry, derive_key, existing_npm, existing_pip,
        insert_dep, load_script, merge_npm, merge_pip, parse_script_meta, resolve_script,
        script_name, set_npm, set_pip, source_value, validate_key,
    };

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        parsed: AddArgs,
        layout: &PathLayout,
    ) -> Result<(PathBuf, String), String> {
        let source = resolve_script(&parsed.script)?;
        let name = script_name(&source)?;
        let kind = ScriptKind::from_name(&name)
            .ok_or_else(|| format!("Unsupported script type: {name}"))?;
        let content = load_script(&source, layout)?;
        let text = std::str::from_utf8(&content).map_err(|_| {
            format!(
                "Script is not valid UTF-8; cannot read its byk-alias block: {}",
                source_value(&source)
            )
        })?;
        let meta = parse_script_meta(text, kind)?;

        let key = match &parsed.key {
            Some(key) => {
                validate_key(key)?;
                key.clone()
            }
            None => {
                match meta
                    .as_ref()
                    .and_then(|meta| meta.name.as_deref())
                    .filter(|name| !name.trim().is_empty())
                {
                    Some(name) => {
                        validate_key(name)?;
                        name.to_string()
                    }
                    None => derive_key(&name)?,
                }
            }
        };
        let description = parsed.description.or_else(|| {
            meta.as_ref()
                .and_then(|meta| meta.desc.clone())
                .filter(|desc| !desc.is_empty())
        });
        let (incoming_pip, incoming_npm) =
            meta.map(|meta| (meta.pip, meta.npm)).unwrap_or_default();

        let entry = dep_entry(&source_value(&source), &key, &name);
        let dep = parse_deps(&json!({ "files": [entry.clone()] }))
            .map_err(|err| format!("Cannot add the script: {err}"))?
            .files
            .into_iter()
            .next()
            .ok_or_else(|| "internal error: no entry planned".to_string())?;

        let hint = Some(format!(
            "Hint: create it with {}{} init",
            scope.token(),
            stem
        ));
        let (path, mut root) = edit::load_object(scope, stem, layout, hint, "add")?;
        let identity =
            deps_identity(&path).ok_or_else(|| format!("Not an alias file: {}", path.display()))?;

        let dest = vec!["add".to_string(), key.clone(), name.clone()];
        let target = identity.dir.join("add").join(&key).join(&name);
        if target.symlink_metadata().is_ok() {
            return Err(format!(
                "Target already exists: {}\nHint: remove it first, or pass a different --as",
                target.display()
            ));
        }

        let (merged_pip, to_install_pip, has_pip, merged_npm, to_install_npm) = {
            let Value::Object(object) = &root else {
                return Err(format!("Not an alias file: {}", path.display()));
            };
            if object.contains_key(&key) {
                return Err(format!(
                    "Alias already exists: {key}\nHint: remove it first, or pass a different --as"
                ));
            }
            let existing = existing_pip(object)?;
            let has_pip = !existing.is_empty() || !incoming_pip.is_empty();
            let (merged_pip, to_install_pip) = if incoming_pip.is_empty() {
                (Vec::new(), Vec::new())
            } else {
                let (merged, install) = merge_pip(&existing, &incoming_pip)?;
                (merged, install)
            };
            let existing_npm = existing_npm(object)?;
            let (merged_npm, to_install_npm) = if incoming_npm.is_empty() {
                (Vec::new(), Vec::new())
            } else {
                let (merged, install) = merge_npm(&existing_npm, &incoming_npm)?;
                (merged, install)
            };
            (
                merged_pip,
                to_install_pip,
                has_pip,
                merged_npm,
                to_install_npm,
            )
        };

        {
            let Value::Object(object) = &mut root else {
                return Err(format!("Not an alias file: {}", path.display()));
            };
            insert_dep(object, entry, &dest)?;
            if !incoming_pip.is_empty() {
                set_pip(object, &merged_pip)?;
            }
            if !incoming_npm.is_empty() {
                set_npm(object, &merged_npm)?;
            }
            let command = command_for(kind, &key, &name);
            object.insert(key.clone(), node(&command, description.as_deref(), has_pip));
        }

        edit::store_object(&path, &root)?;

        if let Err(err) =
            deps_apply::install_asset_bytes(&identity.dir, &identity.key, &dep, &content)
        {
            return Err(format!(
                "{err}\nThe alias was added, but its script or dependency state was not fully installed.\nHint: run `byk {} deps install`",
                build_file_key(stem, scope)
            ));
        }

        if !to_install_pip.is_empty()
            && let Err(err) = deps_apply::install_pip(&identity.dir, &to_install_pip)
        {
            return Err(format!(
                "{err}\nThe alias and $deps.pip were saved, but the Python packages were not installed.\nHint: run `byk {} deps install`",
                build_file_key(stem, scope)
            ));
        }

        if !to_install_npm.is_empty()
            && let Err(err) = deps_apply::install_npm(&identity.dir, &to_install_npm)
        {
            return Err(format!(
                "{err}\nThe alias and $deps.npm were saved, but the npm packages were not installed.\nHint: run `byk {} deps install`",
                build_file_key(stem, scope)
            ));
        }

        Ok((path, key))
    }

    fn node(command: &str, description: Option<&str>, with_venv: bool) -> Value {
        let mut node = Map::new();
        node.insert("$cmd".to_string(), Value::String(command.to_string()));
        node.insert(
            "$mode".to_string(),
            Value::String(Mode::Silent.as_str().to_string()),
        );
        if with_venv {
            node.insert(
                "$paths".to_string(),
                json!([format!("${{{DEPS_PIP_BIN_VAR}}}")]),
            );
        }
        if let Some(description) = description {
            node.insert("$desc".to_string(), Value::String(description.to_string()));
        }
        Value::Object(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::fs;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(
            temp.path().to_path_buf(),
            temp.path().join(".byk").join("alias"),
        )
    }

    fn prepare(layout: &PathLayout, content: &str) -> PathBuf {
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let path = layout.alias_dir().join("ops.byk.json");
        fs::write(&path, content).unwrap();
        path
    }

    fn script(temp: &tempfile::TempDir, name: &str) -> PathBuf {
        script_with(temp, name, "print('hi')\n")
    }

    fn script_with(temp: &tempfile::TempDir, name: &str, body: &str) -> PathBuf {
        let path = temp.path().join(name);
        fs::write(&path, body).unwrap();
        path
    }

    fn read(path: &PathBuf) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn slash(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    fn deps_dir(layout: &PathLayout, stem: &str) -> PathBuf {
        layout.alias_dir().join(".byk_deps").join(stem)
    }

    #[test]
    fn parses_script_with_defaults() {
        let parsed = parse_args(&args(&["script", "./x.py"])).unwrap();
        assert_eq!(parsed.script, "./x.py");
        assert_eq!(parsed.key, None);
        assert_eq!(parsed.description, None);
    }

    #[test]
    fn parses_options_in_any_position() {
        let parsed = parse_args(&args(&[
            "script", "--as", "hello", "./x.py", "--desc", "desc",
        ]))
        .unwrap();
        assert_eq!(parsed.script, "./x.py");
        assert_eq!(parsed.key.as_deref(), Some("hello"));
        assert_eq!(parsed.description.as_deref(), Some("desc"));
    }

    #[test]
    fn rejects_missing_unknown_and_extra_arguments() {
        assert!(
            parse_args(&[])
                .unwrap_err()
                .contains("requires a subcommand")
        );
        assert!(
            parse_args(&args(&["bogus", "x.py"]))
                .unwrap_err()
                .contains("Unknown add command")
        );
        assert_eq!(
            parse_args(&args(&["script"])).unwrap_err(),
            "add script requires a .py, .js, .mjs or .cjs file or URL"
        );
        assert_eq!(
            parse_args(&args(&["script", "a.py", "b.py"])).unwrap_err(),
            "add script takes exactly one source"
        );
        assert!(
            parse_args(&args(&["script", "x.py", "--bad"]))
                .unwrap_err()
                .contains("Unknown option")
        );
    }

    #[test]
    fn rejects_duplicate_and_empty_options() {
        assert_eq!(
            parse_args(&args(&["script", "x.py", "--as", "a", "--as", "b"])).unwrap_err(),
            "Duplicate option: --as"
        );
        assert_eq!(
            parse_args(&args(&["script", "x.py", "--as"])).unwrap_err(),
            "Option --as requires a value"
        );
        assert_eq!(
            parse_args(&args(&["script", "x.py", "--as", ""])).unwrap_err(),
            "Option --as requires a non-empty value"
        );
    }

    #[test]
    fn command_uses_python_and_the_deps_dir() {
        let command = command_for(ScriptKind::Python, "hello", "hello.py");
        assert!(command.starts_with("${python} "), "{command}");
        assert!(command.ends_with(" ${...args}"), "{command}");
        assert!(
            command.contains("${deps_dir}/add/hello/hello.py"),
            "{command}"
        );
    }

    #[test]
    fn command_uses_node_for_javascript() {
        let command = command_for(ScriptKind::Node, "hello", "hello.mjs");
        assert!(command.starts_with("node "), "{command}");
        assert!(command.ends_with(" ${...args}"), "{command}");
        assert!(
            command.contains("${deps_dir}/add/hello/hello.mjs"),
            "{command}"
        );
    }

    #[test]
    fn parses_byk_alias_metadata() {
        let source = r#"# /// byk-alias
# name = "hello"
# desc = "A simple \"hello\" program"
# pip = ["requests<3", "rich",]
# ///
print('hi')
"#;
        let meta = parse_script_meta(source, ScriptKind::Python)
            .unwrap()
            .unwrap();
        assert_eq!(meta.name.as_deref(), Some("hello"));
        assert_eq!(meta.desc.as_deref(), Some("A simple \"hello\" program"));
        assert_eq!(meta.pip, ["requests<3", "rich"]);

        let escaped = r#"# /// byk-alias
# name = "a\tb\u4e2d"
# ///
"#;
        let meta = parse_script_meta(escaped, ScriptKind::Python)
            .unwrap()
            .unwrap();
        assert_eq!(meta.name.as_deref(), Some("a\tb中"));

        let bom = "\u{feff}# /// byk-alias\n# name = \"x\"\n# ///\n";
        let meta = parse_script_meta(bom, ScriptKind::Python).unwrap().unwrap();
        assert_eq!(meta.name.as_deref(), Some("x"));

        assert_eq!(
            parse_script_meta("print('hi')\n", ScriptKind::Python).unwrap(),
            None
        );
    }

    #[test]
    fn parses_javascript_byk_alias_blocks() {
        let block = "/* /// byk-alias\nname = \"hello\"\ndesc = \"node tool\"\nnpm = [\"chalk@^5\", \"@scope/pkg\",]\n/// */\nconsole.log('hi')\n";
        let meta = parse_script_meta(block, ScriptKind::Node).unwrap().unwrap();
        assert_eq!(meta.name.as_deref(), Some("hello"));
        assert_eq!(meta.desc.as_deref(), Some("node tool"));
        assert_eq!(meta.npm, ["chalk@^5", "@scope/pkg"]);

        let jsdoc =
            "/**\n * /// byk-alias\n * name = \"doc\"\n * npm = [\"commander\"]\n * ///\n */\n";
        let meta = parse_script_meta(jsdoc, ScriptKind::Node).unwrap().unwrap();
        assert_eq!(meta.name.as_deref(), Some("doc"));
        assert_eq!(meta.npm, ["commander"]);

        let line = "// /// byk-alias\n// name = \"line\"\n// ///\n";
        let meta = parse_script_meta(line, ScriptKind::Node).unwrap().unwrap();
        assert_eq!(meta.name.as_deref(), Some("line"));

        let hashed = "/*\n# /// byk-alias\n# name = \"hashed\"\n# ///\n*/\n";
        let meta = parse_script_meta(hashed, ScriptKind::Node)
            .unwrap()
            .unwrap();
        assert_eq!(meta.name.as_deref(), Some("hashed"));

        assert_eq!(
            parse_script_meta("console.log('hi')\n", ScriptKind::Node).unwrap(),
            None
        );
    }

    #[test]
    fn rejects_bad_byk_alias_blocks() {
        for source in [
            "# /// byk-alias\n# name = \"x\"\n",
            "# /// byk-alias\n# pipp = []\n# ///\n",
            "# /// byk-alias\n# name = \"x\"\n# name = \"y\"\n# ///\n",
            "# /// byk-alias\n# name = x\n# ///\n",
            "# /// byk-alias\n# pip = \"x\"\n# ///\n",
            "# /// byk-alias\n# pip = [\"a\",, \"b\"]\n# ///\n",
            "# /// byk-alias\n# ///\n# /// byk-alias\n# ///\n",
            "# /// byk-alias\nnot a comment\n# ///\n",
        ] {
            assert!(
                parse_script_meta(source, ScriptKind::Python).is_err(),
                "{source:?}"
            );
        }

        for source in [
            "/* /// byk-alias\nname = \"x\"\n*/\n",
            "/* /// byk-alias\nbogus = []\n/// */\n",
            "/* /// byk-alias\nnpm = \"chalk\"\n/// */\n",
        ] {
            assert!(
                parse_script_meta(source, ScriptKind::Node).is_err(),
                "{source:?}"
            );
        }
    }

    #[test]
    fn merges_pip_and_reports_conflicts() {
        let (merged, install) = merge_pip(
            &["requests<3".to_string()],
            &[
                "requests<3".to_string(),
                "rich".to_string(),
                "rich".to_string(),
                "requests<3".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(merged, ["requests<3".to_string(), "rich".to_string()]);
        assert_eq!(install, ["requests<3".to_string(), "rich".to_string()]);

        assert!(
            merge_pip(&["requests<3".to_string()], &["requests>=3".to_string()])
                .unwrap_err()
                .contains("pip conflict")
        );
        assert!(merge_pip(&[], &["requests<3".to_string(), "Requests>=3".to_string()]).is_err());

        let (merged, _) = merge_pip(
            &["https://e.com/a.whl".to_string()],
            &["https://e.com/a.whl".to_string()],
        )
        .unwrap();
        assert_eq!(merged, ["https://e.com/a.whl".to_string()]);
    }

    #[test]
    fn merges_npm_and_reports_conflicts() {
        let (merged, install) = merge_npm(
            &["chalk@^4".to_string()],
            &[
                "chalk@^4".to_string(),
                "commander".to_string(),
                "commander".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(merged, ["chalk@^4".to_string(), "commander".to_string()]);
        assert_eq!(install, ["chalk@^4".to_string(), "commander".to_string()]);

        assert!(
            merge_npm(&["chalk@^4".to_string()], &["chalk@^5".to_string()])
                .unwrap_err()
                .contains("npm conflict")
        );
        assert!(
            merge_npm(
                &[],
                &["@scope/pkg@1".to_string(), "@scope/pkg@2".to_string()]
            )
            .is_err()
        );

        let spec = "git+https://e.com/a.git".to_string();
        let (merged, _) = merge_npm(&[spec.clone()], &[spec.clone()]).unwrap();
        assert_eq!(merged, [spec]);
    }

    #[test]
    fn uses_metadata_name_and_description() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        prepare(&layout, "{}");
        let body =
            "# /// byk-alias\n# name = \"hello\"\n# desc = \"from meta\"\n# ///\nprint('hi')\n";
        let source = script_with(&temp, "tool.py", body);

        let (path, key) = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();

        assert_eq!(key, "hello");
        let value = read(&path);
        assert_eq!(value["hello"]["$desc"], json!("from meta"));
        assert_eq!(value["$deps"]["files"][0]["owner"], json!("hello"));
        assert_eq!(
            fs::read_to_string(deps_dir(&layout, "ops").join("add/hello/tool.py")).unwrap(),
            body
        );
    }

    #[test]
    fn cli_options_override_metadata() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        prepare(&layout, "{}");
        let body = "# /// byk-alias\n# name = \"meta\"\n# desc = \"meta desc\"\n# ///\n";
        let source = script_with(&temp, "tool.py", body);

        let (path, key) = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[
                "script",
                "--as",
                "cli",
                "--desc",
                "cli desc",
                source.to_str().unwrap(),
            ]),
            &layout,
        )
        .unwrap();

        assert_eq!(key, "cli");
        let value = read(&path);
        assert_eq!(value["cli"]["$desc"], json!("cli desc"));
        assert!(deps_dir(&layout, "ops").join("add/cli/tool.py").is_file());
    }

    #[test]
    fn rejects_invalid_metadata_name_without_cli_key() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        prepare(&layout, "{}");
        let body = "# /// byk-alias\n# name = \"bad name\"\n# ///\n";
        let source = script_with(&temp, "tool.py", body);

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();
        assert!(err.contains("Invalid alias key"), "{err}");

        let (_, key) = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", "--as", "ok", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();
        assert_eq!(key, "ok");
    }

    #[test]
    fn pip_conflicts_fail_before_writing() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let original = r#"{"$deps":{"pip":["requests<3"]}}"#;
        let path = prepare(&layout, original);
        let body = "# /// byk-alias\n# pip = [\"requests>=3\"]\n# ///\n";
        let source = script_with(&temp, "tool.py", body);

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", "--as", "tool", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.contains("pip conflict"), "{err}");
        assert_eq!(fs::read_to_string(path).unwrap(), original);
        assert!(!deps_dir(&layout, "ops").join("add/tool/tool.py").exists());
    }

    #[test]
    fn derives_the_key_from_the_file_stem() {
        assert_eq!(derive_key("hello.py").unwrap(), "hello");
        assert_eq!(derive_key("中文.py").unwrap(), "中文");
        assert!(derive_key("a.b.py").is_err());
        assert!(derive_key(".py").is_err());
    }

    #[test]
    fn resolves_remote_scripts() {
        for source in [
            "https://e.com/bin/tool.py",
            "http://127.0.0.1:8080/a/../tool.py",
        ] {
            let resolved = resolve_script(source).unwrap();
            assert!(matches!(resolved, ScriptSource::Remote(_)), "{source}");
            assert_eq!(script_name(&resolved).unwrap(), "tool.py");
        }
        assert_eq!(
            source_value(&resolve_script("https://e.com/a/../tool.py").unwrap()),
            "https://e.com/tool.py"
        );
        assert_eq!(
            source_value(&resolve_script("github:user/repo/tool.py").unwrap()),
            "https://raw.githubusercontent.com/user/repo/HEAD/tool.py"
        );
        assert_eq!(
            source_value(&resolve_script("gitee:user/repo@v1/tool.py").unwrap()),
            "https://gitee.com/user/repo/raw/v1/tool.py"
        );
        assert_eq!(
            source_value(&resolve_script("github:user/repo@feature/x#bin/tool.py").unwrap()),
            "https://raw.githubusercontent.com/user/repo/feature/x/bin/tool.py"
        );
    }

    #[test]
    fn rejects_bad_remote_sources() {
        for source in [
            "ftp://e.com/tool.py",
            "https:/e.com/tool.py",
            "https://e.com/tool.txt",
            "https://e.com/",
            "https://user:pass@e.com/tool.py",
            "https://e.com/tool.py?token=x",
            "https://e.com/{tool}.py",
            "github:user/repo",
            "github:user/repo/",
            "github:user/repo/tool.txt",
            "gitee:user/repo",
            "github:",
            "gitee:",
        ] {
            assert!(resolve_script(source).is_err(), "{source}");
        }
    }

    #[test]
    fn validates_keys_as_single_path_segments() {
        assert!(validate_key("hello").is_ok());
        assert!(validate_key("中文").is_ok());
        for bad in ["", "-x", "a.b", "a@b", "a b", "a/b", "$x", "con", "NUL"] {
            assert!(validate_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn refuses_non_python_and_missing_sources() {
        let temp = tempfile::tempdir().unwrap();
        let note = temp.path().join("x.txt");
        fs::write(&note, "hi").unwrap();

        assert!(
            resolve_script(note.to_str().unwrap())
                .unwrap_err()
                .contains("expected a .py, .js, .mjs or .cjs file")
        );
        assert!(
            resolve_script(temp.path().join("missing.py").to_str().unwrap())
                .unwrap_err()
                .contains("Script not found")
        );

        for name in ["x.py", "x.js", "x.mjs", "x.cjs"] {
            let path = temp.path().join(name);
            fs::write(&path, "").unwrap();
            assert!(resolve_script(path.to_str().unwrap()).is_ok(), "{name}");
        }
        let ts = temp.path().join("x.ts");
        fs::write(&ts, "").unwrap();
        assert!(resolve_script(ts.to_str().unwrap()).is_err());
    }

    #[test]
    fn refuses_braces_in_the_source_path() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("{x}");
        fs::create_dir(&dir).unwrap();
        let path = dir.join("x.py");
        fs::write(&path, "print('hi')").unwrap();

        let err = resolve_script(path.to_str().unwrap()).unwrap_err();
        assert!(err.contains("placeholder syntax"), "{err}");
    }

    #[test]
    fn adds_a_silent_alias_by_default() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, "{}\n");
        let source = script(&temp, "hello.py");

        run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();

        let value = read(&path);
        let node = &value["hello"];
        assert_eq!(node["$mode"], json!("silent"));
        assert!(node.get("$paths").is_none(), "{node}");
        let command = node["$cmd"].as_str().unwrap();
        assert!(command.starts_with("${python} "), "{command}");
        assert!(command.ends_with(" ${...args}"), "{command}");
        assert!(
            command.contains("${deps_dir}/add/hello/hello.py"),
            "{command}"
        );
        assert!(!command.contains(&slash(&source)), "{command}");

        let files = &value["$deps"]["files"];
        assert_eq!(files[0]["src"], json!(slash(&canonical(&source))));
        assert_eq!(files[0]["to"], json!("add/hello"));
        assert_eq!(files[0]["name"], json!("hello.py"));
        assert_eq!(files[0]["owner"], json!("hello"));

        let dir = deps_dir(&layout, "ops");
        let copied = dir.join("add/hello/hello.py");
        assert!(copied.is_file(), "{}", copied.display());
        let manifest = read(&dir.join(".byk-deps.json"));
        assert_eq!(manifest["entries"][0]["dest"], json!("add/hello/hello.py"));
        assert_eq!(
            manifest["entries"][0]["src"],
            json!(slash(&canonical(&source)))
        );
    }

    #[test]
    fn pip_aliases_add_the_venv_to_paths() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        prepare(&layout, r#"{"$deps":{"pip":["requests"]}}"#);
        let source = script(&temp, "tool.py");

        let (path, key) = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", "--as", "tool", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();

        assert_eq!(key, "tool");
        let value = read(&path);
        assert_eq!(value["tool"]["$paths"], json!(["${deps_pip_bin}"]));
        assert_eq!(value["$deps"]["pip"], json!(["requests"]));
    }

    #[test]
    fn adds_a_node_script_with_the_node_command() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, "{}");
        let source = script_with(&temp, "hello.mjs", "console.log('hi')\n");

        let (_, key) = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();

        assert_eq!(key, "hello");
        let value = read(&path);
        let command = value["hello"]["$cmd"].as_str().unwrap();
        assert!(command.starts_with("node "), "{command}");
        assert!(
            command.contains("${deps_dir}/add/hello/hello.mjs"),
            "{command}"
        );
        assert!(value["hello"].get("$paths").is_none());
        assert_eq!(value["$deps"]["files"][0]["name"], json!("hello.mjs"));
        assert!(
            deps_dir(&layout, "ops")
                .join("add/hello/hello.mjs")
                .is_file()
        );
    }

    #[test]
    fn npm_conflicts_fail_before_writing() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let original = r#"{"$deps":{"npm":["chalk@^4"]}}"#;
        let path = prepare(&layout, original);
        let body = "/* /// byk-alias\nnpm = [\"chalk@^5\"]\n/// */\n";
        let source = script_with(&temp, "tool.js", body);

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", "--as", "tool", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.contains("npm conflict"), "{err}");
        assert_eq!(fs::read_to_string(path).unwrap(), original);
        assert!(!deps_dir(&layout, "ops").join("add/tool/tool.js").exists());
    }

    #[test]
    fn adds_an_object_with_description() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, r#"{"keep":"echo keep"}"#);
        let source = script(&temp, "tool.py");

        run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[
                "script",
                source.to_str().unwrap(),
                "--as",
                "run",
                "--desc",
                "Run it",
            ]),
            &layout,
        )
        .unwrap();

        let value = read(&path);
        assert_eq!(value["keep"], json!("echo keep"));
        assert_eq!(value["run"]["$desc"], json!("Run it"));
        assert_eq!(value["run"]["$mode"], json!("silent"));
        assert!(
            value["run"]["$cmd"]
                .as_str()
                .unwrap()
                .starts_with("${python} ")
        );
        assert_eq!(value["$deps"]["files"][0]["owner"], json!("run"));
        assert_eq!(value["$deps"]["files"][0]["to"], json!("add/run"));
        assert!(deps_dir(&layout, "ops").join("add/run/tool.py").is_file());
    }

    #[test]
    fn refuses_an_existing_key() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        prepare(&layout, r#"{"hello":"echo hi"}"#);
        let source = script(&temp, "hello.py");

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("Alias already exists: hello"), "{err}");
    }

    #[test]
    fn missing_file_hints_init() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = script(&temp, "hello.py");

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("File not found:"), "{err}");
        assert!(err.contains("alias@ops init"), "{err}");
    }

    #[test]
    fn refuses_link_files() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        prepare(&layout, r#"["shared.byk.json"]"#);
        let source = script(&temp, "hello.py");

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["script", source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(
            err.starts_with("Cannot add aliases in a link file:"),
            "{err}"
        );
    }
}
