//! `byk add --scripts`：把脚本变成 `scripts_<key>.byk.json` 里的别名。
//!
//! 别名文件是唯一的事实来源：脚本本体、额外文件与 pip/npm 包都写进 `$deps`，
//! 落盘后再跑 `deps install`。脚本头的 `byk-alias` 块提供 name / desc / files /
//! pip / npm；没写 name 时 key 取文件名。
//!
//! `byk.tap.json` 里以脚本后缀结尾的字符串条目走同一套解析（[`tap_entry`]），
//! 区别只在 key：索引的 key 就是这个别名的名字，脚本头部的 `name` 只属于
//! `--scripts`。

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::builtin::file::source::{Forge, fetch_script, forge_script_url};
use crate::builtin::file::verbs::deps;
use crate::deps::Origin;
use crate::model::{DEFAULT_DOMAIN, PathLayout, Scope};
use crate::net::mirror::{carries_credentials, display_url};
use crate::resolve::{PYTHON_VAR, validate_filename};
use crate::utils::path::{canonical, expand_home};
use crate::utils::quote::quote;

use super::ledger;

pub(super) fn run(source: &str, layout: &PathLayout) -> Result<(), String> {
    let plan = plan(source, None, layout)?;
    check_available(&plan, layout)?;

    let path = write_alias_file(&plan, layout)?;
    if let Err(message) = record(&plan, layout) {
        let _ = fs::remove_file(&path);
        return Err(message);
    }
    eprintln!("Installed {} to {}", plan.triple(), path.display());

    install_deps(&plan.stem, layout)
}

/// tap 索引里的脚本条目：key 由索引给出，其余解析与 `--scripts` 完全一致。
///
/// 返回的是生成好的别名文件正文——它与 `add --scripts` 落盘的样子一模一样，
/// 调用方只管把它当成一份普通来源。
pub(crate) fn tap_entry(raw: &str, key: &str, layout: &PathLayout) -> Result<Vec<u8>, String> {
    let plan = plan(raw, Some(key), layout)?;
    let document = Value::Object(alias_document(&plan));
    crate::utils::json::pretty_line(&document).map(String::into_bytes)
}

/// 指针最后一段带脚本后缀就是脚本条目；查询串与片段不算文件名。
pub(crate) fn is_script_target(target: &str) -> bool {
    let path = target.split(['?', '#']).next().unwrap_or(target);
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    Kind::from_name(name).is_some()
}

fn install_deps(stem: &str, layout: &PathLayout) -> Result<(), String> {
    let scope = Scope::Named(DEFAULT_DOMAIN.to_string());
    let (target, declared) = deps::declaration(&scope, stem, layout)?;
    match declared {
        Some(decl) => deps::install(&scope, stem, &target, layout, &decl, false),
        None => Ok(()),
    }
}

#[derive(Debug)]
struct Plan {
    key: String,
    /// `scripts_<key>`：别名文件名，也是依赖目录名。
    stem: String,
    kind: Kind,
    /// 脚本在依赖目录里的文件名。
    name: String,
    /// 脚本的绝对地址：本机路径或 http(s) URL。
    src: String,
    files: Vec<String>,
    pip: Vec<String>,
    npm: Vec<String>,
    desc: Option<String>,
}

impl Plan {
    fn triple(&self) -> String {
        format!("{}/{}", ledger::SCRIPT_SCOPE, self.key)
    }
}

/// `key` 是按索引来的名字：给了就压过脚本头部的 `name`，两者不一致时提醒一次。
fn plan(raw: &str, key: Option<&str>, layout: &PathLayout) -> Result<Plan, String> {
    let source = resolve_source(raw)?;
    let name = script_name(&source)?;
    let label = source.label();
    let kind = Kind::from_name(&name).ok_or_else(|| {
        format!("Not a Python or Node.js script (expected a .py, .js, .mjs or .cjs file): {label}")
    })?;

    let content = load(&source, layout)?;
    let text =
        std::str::from_utf8(&content).map_err(|_| format!("Script is not valid UTF-8: {label}"))?;
    let meta = parse_meta(text, kind)?.unwrap_or_default();

    let (key, fix) = match key {
        Some(key) => (index_key(key, meta.name.as_deref()), INDEX_HINT),
        None => (
            match meta.name.as_deref().map(str::trim) {
                Some(name) if !name.is_empty() => name.to_string(),
                _ => derive_key(&name)?,
            },
            SCRIPT_HINT,
        ),
    };
    validate_key(&key, fix)?;

    if kind == Kind::Node && !meta.pip.is_empty() {
        return Err("\"pip\" only applies to Python scripts".to_string());
    }
    if kind == Kind::Python && !meta.npm.is_empty() {
        return Err("\"npm\" only applies to Node.js scripts".to_string());
    }

    Ok(Plan {
        stem: format!("{}_{}", ledger::SCRIPT_SCOPE, key),
        key,
        kind,
        files: resolve_files(&meta.files, &source)?,
        pip: clean_packages(&meta.pip, "pip")?,
        npm: clean_packages(&meta.npm, "npm")?,
        desc: meta.desc.filter(|desc| !desc.is_empty()),
        src: source.src(),
        name,
    })
}

/// 脚本来源：本机文件，或规范化后的 http(s) 地址。
#[derive(Debug)]
enum Source {
    Local(PathBuf),
    Remote(String),
}

impl Source {
    fn label(&self) -> String {
        match self {
            Self::Local(path) => path.display().to_string(),
            Self::Remote(url) => display_url(url),
        }
    }

    fn src(&self) -> String {
        match self {
            Self::Local(path) => path.to_string_lossy().replace('\\', "/"),
            Self::Remote(url) => url.clone(),
        }
    }
}

/// 本机路径必须是存在的脚本文件；URL 与 `github:` / `gitee:` 前缀走远程。
///
/// 含花括号的来源会被执行期的占位符扫描当成模板，必须在落盘前拒绝。
fn resolve_source(raw: &str) -> Result<Source, String> {
    if let Some((scheme, _)) = raw.split_once("://") {
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(format!(
                "Unsupported script source scheme: {scheme}\nHint: only http and https URLs are supported"
            ));
        }
        return remote(raw);
    }
    if let Some((head, rest)) = raw.split_once(':')
        && let Some(forge) = Forge::parse(head)
        && !rest.starts_with("//")
    {
        return remote(&forge_script_url(forge, rest)?);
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
    let path = canonical(&path);
    check_braces(&path.to_string_lossy())?;
    Ok(Source::Local(path))
}

/// 远程地址不落盘凭证：query 与 userinfo 都可能泄密。
fn remote(raw: &str) -> Result<Source, String> {
    check_braces(&display_url(raw))?;
    if carries_credentials(raw) {
        return Err(format!(
            "Remote script URL must not carry credentials or a query string: {}\nHint: download the script and add the local file instead",
            display_url(raw)
        ));
    }
    Ok(Source::Remote(raw.to_string()))
}

fn check_braces(text: &str) -> Result<(), String> {
    if text.contains('{') || text.contains('}') {
        return Err(format!(
            "Script source contains a brace, which byk treats as placeholder syntax: {text}\nHint: move the script to a path without braces"
        ));
    }
    Ok(())
}

fn script_name(source: &Source) -> Result<String, String> {
    match source {
        Source::Local(path) => path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
            .ok_or_else(|| format!("Script file name is not valid UTF-8: {}", path.display())),
        Source::Remote(url) => last_segment(url)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .ok_or_else(|| {
                format!(
                    "Cannot derive a script name from {}\nHint: use a URL whose last path segment ends with .py, .js, .mjs or .cjs",
                    display_url(url)
                )
            }),
    }
}

fn last_segment(url: &str) -> Option<&str> {
    let rest = url.split_once("://").map(|(_, rest)| rest)?;
    let path = rest.split_once('/').map(|(_, path)| path)?;
    path.split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
}

fn load(source: &Source, layout: &PathLayout) -> Result<Vec<u8>, String> {
    match source {
        Source::Local(path) => {
            fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))
        }
        Source::Remote(url) => {
            eprintln!("Downloading {} ...", display_url(url));
            fetch_script(url, layout)
        }
    }
}

/// 脚本类型决定执行命令与注释语法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Python,
    Node,
}

impl Kind {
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

    fn from_name(name: &str) -> Option<Self> {
        name.rsplit_once('.')
            .and_then(|(_, ext)| Self::from_extension(ext))
    }

    fn runner(self) -> String {
        match self {
            Self::Python => format!("${{{PYTHON_VAR}}}"),
            Self::Node => "node".to_string(),
        }
    }
}

fn derive_key(name: &str) -> Result<String, String> {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    if stem.is_empty() || !validate_filename(stem) {
        return Err(format!(
            "Cannot derive an alias key from {name}\nHint: add `name = \"...\"` to the byk-alias block; keys allow letters, digits, '-' and '_'"
        ));
    }
    Ok(stem.to_string())
}

/// 键不合法时该改哪儿：两种来源的修法不同，`--scripts` 改脚本头，索引条目改 key。
const SCRIPT_HINT: &str = "set `name` in the byk-alias block to another key";
const INDEX_HINT: &str = "rename the key in byk.tap.json";

fn validate_key(key: &str, fix: &str) -> Result<(), String> {
    if key.is_empty() || key.starts_with('-') || !validate_filename(key) {
        return Err(format!(
            "Invalid alias key: {key:?}\nHint: keys allow letters, digits, '-' and '_'; {fix}"
        ));
    }
    if crate::builtin::parse_name(key).is_some() {
        return Err(format!(
            "Invalid alias key: {key:?} is a built-in command name\nHint: {fix}"
        ));
    }
    Ok(())
}

/// 索引的 key 就是这个别名的名字：`add` / `remove` 拿它寻址，换个名字就再也对不上。
///
/// 脚本头部的 `name` 因此只属于 `--scripts`；两者不一致时提醒一句，仍按 key 落盘。
fn index_key(key: &str, declared: Option<&str>) -> String {
    let declared = declared.map(str::trim).filter(|name| !name.is_empty());
    if let Some(declared) = declared.filter(|name| *name != key) {
        eprintln!(
            "Warning: byk-alias name {:?} is ignored; the tap key {:?} names the alias",
            declared, key
        );
    }
    key.to_string()
}

/// 脚本头部的 `byk-alias` 块；只认 name / desc / files / pip / npm。
#[derive(Debug, Default, PartialEq, Eq)]
struct Meta {
    name: Option<String>,
    desc: Option<String>,
    files: Vec<String>,
    pip: Vec<String>,
    npm: Vec<String>,
}

/// Python 用 `#` 行注释；Node 用块注释，也接受 `//`、JSDoc 的 `*` 前缀与行首 `#`。
fn parse_meta(source: &str, kind: Kind) -> Result<Option<Meta>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut block: Option<Vec<(usize, String)>> = None;
    let mut parsed = None;

    for (index, raw) in source.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim_end_matches('\r');
        let content = match kind {
            Kind::Python => {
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
            Kind::Node => {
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

/// 去掉 JavaScript 注释的装饰；`///` 开头的行保持原样，它是块标记。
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
    text.trim_start_matches(['*', '#']).trim_start().to_string()
}

fn parse_meta_lines(lines: &[(usize, String)]) -> Result<Meta, String> {
    let mut meta = Meta::default();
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
            "files" => meta.files = parse_array(value, *line_no, "files")?,
            "pip" => meta.pip = parse_array(value, *line_no, "pip")?,
            "npm" => meta.npm = parse_array(value, *line_no, "npm")?,
            other => {
                return Err(format!(
                    "line {line_no}: unknown byk-alias field {other:?}; expected \"name\", \"desc\", \"files\", \"pip\" or \"npm\""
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

fn parse_array(value: &str, line_no: usize, field: &str) -> Result<Vec<String>, String> {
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

    segments
        .into_iter()
        .map(|segment| parse_quoted(&segment, line_no))
        .collect()
}

/// 相对 files 按脚本的地址解析：本机脚本拼成同目录路径，远程脚本拼成同目录 URL。
fn resolve_files(files: &[String], source: &Source) -> Result<Vec<String>, String> {
    let origin = match source {
        Source::Local(path) => Origin::File(path.clone()),
        Source::Remote(url) => Origin::Url(url.clone()),
    };
    files
        .iter()
        .map(|spec| {
            let spec = spec.trim();
            if spec.is_empty() {
                return Err("\"files\" entries must not be empty".to_string());
            }
            crate::deps::freeze_src(spec, &origin)
        })
        .collect()
}

fn clean_packages(packages: &[String], field: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for spec in packages {
        let spec = spec.trim();
        if spec.is_empty() {
            return Err(format!("\"{field}\" entries must not be empty"));
        }
        if !out.iter().any(|have| have == spec) {
            out.push(spec.to_string());
        }
    }
    Ok(out)
}

// ── 落盘 ─────────────────────────────────────────────────────────────

fn check_available(plan: &Plan, layout: &PathLayout) -> Result<(), String> {
    let object = ledger::read(&layout.add_ledger_path())?;

    let triple = plan.triple();
    if object.contains_key(&triple) {
        return Err(format!(
            "Already installed: {triple}\nHint: `byk remove {triple}` first"
        ));
    }
    if let Some((other, _)) = object
        .iter()
        .find(|(_, value)| value.as_str() == Some(plan.stem.as_str()))
    {
        return Err(format!(
            "File name collision: {:?} and {:?} both map to {}.byk.json\nHint: `byk remove {}` first",
            other, triple, plan.stem, other
        ));
    }

    let file = alias_path(layout, &plan.stem);
    match fs::symlink_metadata(&file) {
        Ok(_) => Err(format!(
            "File already exists: {}\nHint: it was not installed by `byk add`; move or remove it first",
            file.display()
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Failed to inspect {}: {e}", file.display())),
    }
}

fn alias_path(layout: &PathLayout, stem: &str) -> PathBuf {
    layout.alias_dir().join(format!("{stem}.byk.json"))
}

fn alias_document(plan: &Plan) -> Map<String, Value> {
    let mut files = Vec::with_capacity(plan.files.len() + 1);
    files.push(json!({ "src": plan.src, "name": plan.name }));
    files.extend(plan.files.iter().map(|spec| json!(spec)));

    let mut deps = Map::new();
    deps.insert("files".to_string(), Value::Array(files));
    if !plan.pip.is_empty() {
        deps.insert("pip".to_string(), json!(plan.pip));
    }
    if !plan.npm.is_empty() {
        deps.insert("npm".to_string(), json!(plan.npm));
    }

    let mut paths = Vec::new();
    if !plan.pip.is_empty() {
        paths.push(json!("${deps_pip_bin}"));
    }
    if !plan.npm.is_empty() {
        paths.push(json!("${deps_npm_bin}"));
    }

    let mut alias = Map::new();
    alias.insert("$cmd".to_string(), json!(command(plan)));
    alias.insert("$mode".to_string(), json!("silent"));
    if let Some(desc) = &plan.desc {
        alias.insert("$desc".to_string(), json!(desc));
    }
    if !paths.is_empty() {
        alias.insert("$paths".to_string(), Value::Array(paths));
    }

    let mut root = Map::new();
    root.insert("$deps".to_string(), Value::Object(deps));
    root.insert(plan.key.clone(), Value::Object(alias));
    root
}

fn command(plan: &Plan) -> String {
    let path = quote(&format!("${{deps_dir}}/{}", plan.name));
    format!("{} {} ${{...args}}", plan.kind.runner(), path)
}

fn write_alias_file(plan: &Plan, layout: &PathLayout) -> Result<PathBuf, String> {
    let path = alias_path(layout, &plan.stem);
    crate::utils::json::write_object(&path, &alias_document(plan))?;
    Ok(path)
}

fn record(plan: &Plan, layout: &PathLayout) -> Result<(), String> {
    let path = layout.add_ledger_path();
    let mut object = ledger::read(&path)?;
    object.insert(plan.triple(), Value::String(plan.stem.clone()));
    ledger::write(&path, &object).map_err(|err| {
        format!(
            "{err}\nHint: the alias file is on disk but not recorded; delete it or fix {} by hand",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn script(temp: &tempfile::TempDir, name: &str, body: &str) -> PathBuf {
        let path = temp.path().join(name);
        fs::write(&path, body).unwrap();
        path
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn slash(path: impl AsRef<Path>) -> String {
        path.as_ref().to_string_lossy().replace('\\', "/")
    }

    /// 只组装文档，不装依赖：pip/npm 的断言不该真的跑一次包管理器。
    fn document(raw: &str, layout: &PathLayout) -> Value {
        Value::Object(alias_document(&plan(raw, None, layout).unwrap()))
    }

    /// 索引条目：key 来自 tap，正文与 `--scripts` 生成的完全一致。
    fn entry(raw: &str, key: &str, layout: &PathLayout) -> Result<Value, String> {
        tap_entry(raw, key, layout).map(|data| serde_json::from_slice(&data).unwrap())
    }

    #[test]
    fn a_plain_script_becomes_a_file_dependency() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(&temp, "hello.py", "print('hi')\n");

        run(source.to_str().unwrap(), &layout).unwrap();

        let path = layout.alias_dir().join("scripts_hello.byk.json");
        let value = read(&path);
        assert_eq!(
            value["$deps"]["files"][0]["src"],
            json!(slash(canonical(&source)))
        );
        assert_eq!(value["$deps"]["files"][0]["name"], json!("hello.py"));
        assert_eq!(value["hello"]["$mode"], json!("silent"));
        let command = format!("${{python}} {} ${{...args}}", quote("${deps_dir}/hello.py"));
        assert_eq!(value["hello"]["$cmd"], json!(command));
        assert!(value["hello"].get("$paths").is_none());

        let copied = layout
            .alias_dir()
            .join(".byk_deps")
            .join("scripts_hello")
            .join("hello.py");
        assert_eq!(fs::read_to_string(copied).unwrap(), "print('hi')\n");
    }

    #[test]
    fn the_ledger_records_the_scripts_triple() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(&temp, "hello.py", "print('hi')\n");

        run(source.to_str().unwrap(), &layout).unwrap();

        assert_eq!(
            crate::utils::json::read_value(&layout.add_ledger_path()).unwrap()["scripts/hello"],
            json!("scripts_hello")
        );
    }

    #[test]
    fn metadata_names_the_alias_and_declares_dependencies() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let body = "# /// byk-alias\n# name = \"greet\"\n# desc = \"say hello\"\n# pip = [\"requests<3\", \"rich\"]\n# files = [\"data.txt\"]\n# ///\nprint('hi')\n";
        let source = script(&temp, "tool.py", body);
        fs::write(temp.path().join("data.txt"), "payload").unwrap();

        let value = document(source.to_str().unwrap(), &layout);

        assert_eq!(value["greet"]["$desc"], json!("say hello"));
        assert_eq!(value["$deps"]["pip"], json!(["requests<3", "rich"]));
        assert_eq!(
            value["$deps"]["files"][1],
            json!(slash(canonical(temp.path()).join("data.txt")))
        );
        assert_eq!(value["greet"]["$paths"], json!(["${deps_pip_bin}"]));
    }

    #[test]
    fn node_scripts_run_with_node() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let body =
            "/* /// byk-alias\nname = \"hello\"\nnpm = [\"chalk@^5\"]\n/// */\nconsole.log('hi')\n";
        let source = script(&temp, "hello.mjs", body);

        let value = document(source.to_str().unwrap(), &layout);

        let command = format!("node {} ${{...args}}", quote("${deps_dir}/hello.mjs"));
        assert_eq!(value["hello"]["$cmd"], json!(command));
        assert_eq!(value["$deps"]["npm"], json!(["chalk@^5"]));
        assert_eq!(value["hello"]["$paths"], json!(["${deps_npm_bin}"]));
    }

    #[test]
    fn the_key_defaults_to_the_file_stem_and_can_come_from_metadata() {
        assert_eq!(derive_key("hello.py").unwrap(), "hello");
        assert_eq!(derive_key("中文.py").unwrap(), "中文");
        assert!(derive_key("a.b.py").is_err());
        assert!(derive_key(".py").is_err());
    }

    #[test]
    fn refuses_keys_that_cannot_be_alias_names() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(&temp, "file.py", "print('hi')\n");

        let err = run(source.to_str().unwrap(), &layout).unwrap_err();

        assert!(err.contains("built-in command name"), "{err}");
        assert!(!layout.alias_dir().join("scripts_file.byk.json").exists());
    }

    #[test]
    fn refuses_an_existing_file_or_ledger_entry() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(&temp, "hello.py", "print('hi')\n");
        run(source.to_str().unwrap(), &layout).unwrap();

        let err = run(source.to_str().unwrap(), &layout).unwrap_err();
        assert_eq!(
            err,
            "Already installed: scripts/hello\nHint: `byk remove scripts/hello` first"
        );

        fs::write(layout.add_ledger_path(), "{}").unwrap();
        let err = run(source.to_str().unwrap(), &layout).unwrap_err();
        assert!(err.starts_with("File already exists:"), "{err}");
    }

    #[test]
    fn rejects_package_managers_that_do_not_match_the_language() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let py = script(
            &temp,
            "a.py",
            "# /// byk-alias\n# npm = [\"chalk\"]\n# ///\n",
        );
        assert!(
            run(py.to_str().unwrap(), &layout)
                .unwrap_err()
                .contains("only applies to Node.js")
        );

        let js = script(
            &temp,
            "b.js",
            "/* /// byk-alias\npip = [\"rich\"]\n/// */\n",
        );
        assert!(
            run(js.to_str().unwrap(), &layout)
                .unwrap_err()
                .contains("only applies to Python")
        );
    }

    #[test]
    fn a_relative_file_dependency_follows_the_script() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir_all(temp.path().join("bin")).unwrap();
        fs::write(temp.path().join("bin/data.txt"), "payload").unwrap();
        let source = script(
            &temp,
            "bin/tool.py",
            "# /// byk-alias\n# files = [\"data.txt\", \"https://e.com/x\"]\n# ///\n",
        );

        let value = document(source.to_str().unwrap(), &layout);

        assert_eq!(
            value["$deps"]["files"][1],
            json!(slash(canonical(temp.path()).join("bin/data.txt")))
        );
        assert_eq!(value["$deps"]["files"][2], json!("https://e.com/x"));

        let remote = Source::Remote("https://e.com/bin/tool.py".to_string());
        assert_eq!(
            resolve_files(&["data.txt".to_string()], &remote).unwrap(),
            ["https://e.com/bin/data.txt"]
        );
    }

    #[test]
    fn resolves_remote_sources_and_forges() {
        for source in ["https://e.com/bin/tool.py", "http://e.com/tool.js"] {
            assert!(matches!(resolve_source(source).unwrap(), Source::Remote(_)));
        }
        assert_eq!(
            resolve_source("github:user/repo/tool.py").unwrap().src(),
            "https://raw.githubusercontent.com/user/repo/HEAD/tool.py"
        );
        assert_eq!(
            resolve_source("gitee:user/repo@v1/tool.py").unwrap().src(),
            "https://gitee.com/user/repo/raw/v1/tool.py"
        );
        assert_eq!(
            resolve_source("github:user/repo@feature/x#bin/tool.py")
                .unwrap()
                .src(),
            "https://raw.githubusercontent.com/user/repo/feature/x/bin/tool.py"
        );
    }

    #[test]
    fn rejects_bad_sources() {
        for source in [
            "ftp://e.com/tool.py",
            "https://user:pass@e.com/tool.py",
            "https://e.com/tool.py?token=x",
            "https://e.com/{tool}.py",
            "github:user/repo",
            "github:user/repo/",
            "github:",
        ] {
            assert!(resolve_source(source).is_err(), "{source}");
        }
        assert!(
            resolve_source("/no/such/script.py")
                .unwrap_err()
                .contains("Script not found")
        );

        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let note = script(&temp, "x.txt", "hi");
        assert!(
            run(note.to_str().unwrap(), &layout)
                .unwrap_err()
                .contains("expected a .py, .js, .mjs or .cjs file")
        );
    }

    #[test]
    fn parses_metadata_blocks() {
        let body = "# /// byk-alias\n# name = \"hello\"\n# desc = \"a \\\"hello\\\" program\"\n# pip = [\"requests<3\", \"rich\",]\n# ///\nprint('hi')\n";
        let meta = parse_meta(body, Kind::Python).unwrap().unwrap();
        assert_eq!(meta.name.as_deref(), Some("hello"));
        assert_eq!(meta.desc.as_deref(), Some("a \"hello\" program"));
        assert_eq!(meta.pip, ["requests<3", "rich"]);

        let meta = parse_meta("print('hi')\n", Kind::Python).unwrap();
        assert_eq!(meta, None);

        let js = "/**\n * /// byk-alias\n * name = \"doc\"\n * files = [\"a.txt\"]\n * ///\n */\n";
        let meta = parse_meta(js, Kind::Node).unwrap().unwrap();
        assert_eq!(meta.name.as_deref(), Some("doc"));
        assert_eq!(meta.files, ["a.txt"]);
    }

    #[test]
    fn rejects_bad_metadata_blocks() {
        for body in [
            "# /// byk-alias\n# name = \"x\"\n",
            "# /// byk-alias\n# bogus = []\n# ///\n",
            "# /// byk-alias\n# name = x\n# ///\n",
            "# /// byk-alias\n# files = \"a.txt\"\n# ///\n",
            "# /// byk-alias\n# name = \"x\"\n# name = \"y\"\n# ///\n",
        ] {
            assert!(parse_meta(body, Kind::Python).is_err(), "{body:?}");
        }
    }

    #[test]
    fn dedupes_packages_and_rejects_empty_entries() {
        assert_eq!(
            clean_packages(&["rich".to_string(), "rich".to_string()], "pip").unwrap(),
            ["rich"]
        );
        assert!(
            clean_packages(&[" ".to_string()], "pip")
                .unwrap_err()
                .contains("must not be empty")
        );
    }

    // ---------- tap 索引里的脚本条目 ----------

    #[test]
    fn a_tap_entry_names_the_alias_after_its_key() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(
            &temp,
            "tool.py",
            "# /// byk-alias\n# name = \"other\"\n# pip = [\"rich\"]\n# ///\nprint('hi')\n",
        );

        let value = entry(source.to_str().unwrap(), "tool", &layout).unwrap();

        assert!(value["tool"].get("$desc").is_none(), "没写 desc 就没有字段");
        assert_eq!(value["$deps"]["pip"], json!(["rich"]));
        assert_eq!(value["$deps"]["files"][0]["name"], json!("tool.py"));
        assert!(
            value.get("other").is_none(),
            "索引的 key 压过脚本头部的 name"
        );
    }

    #[test]
    fn a_tap_entry_runs_node_scripts_with_node() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(&temp, "hello.mjs", "console.log('hi')\n");

        let value = entry(source.to_str().unwrap(), "hello", &layout).unwrap();

        let command = format!("node {} ${{...args}}", quote("${deps_dir}/hello.mjs"));
        assert_eq!(value["hello"]["$cmd"], json!(command));
    }

    #[test]
    fn a_tap_entry_refuses_a_key_it_cannot_be_addressed_by() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let source = script(&temp, "hello.py", "print('hi')\n");

        let err = entry(source.to_str().unwrap(), "file", &layout).unwrap_err();
        assert!(err.contains("is a built-in command name"), "{err}");
        assert!(err.contains("rename the key in byk.tap.json"), "{err}");

        let err = entry(source.to_str().unwrap(), "my.tool", &layout).unwrap_err();
        assert!(err.contains("Invalid alias key:"), "{err}");
    }

    #[test]
    fn recognises_script_targets_by_their_last_segment() {
        for target in [
            "scripts/hello.py",
            "hello.js",
            "https://e.com/bin/hello.mjs",
            "https://e.com/hello.cjs?raw=1",
            "scripts/tool.PY",
        ] {
            assert!(is_script_target(target), "{target}");
        }
        for target in [
            "hello.byk.json",
            "scripts/hello.txt",
            "hello",
            "https://e.com/",
        ] {
            assert!(!is_script_target(target), "{target}");
        }
    }
}
