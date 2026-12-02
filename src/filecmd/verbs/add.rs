//! `add`：把本地或远程资源登记为当前文件的一个别名。
//!
//! v1 只有 `add script`：脚本会复制（本地）或下载（http/https）到依赖目录的
//! `add/<key>/`，同时登记一条 `$deps.files`（`owner` 指向新别名），后续
//! `deps install` 与 `remove` 都按这份声明和清单工作。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::deps::spec::{is_windows_reserved, last_segment, normalize_url};
use crate::deps::types::path_to_slash;
use crate::filecmd::source::{Forge, forge_script_url};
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

    let script = script.ok_or_else(|| "add script requires a .py file or URL".to_string())?;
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

/// 本地来源只接受 `.py` 文件并提供规范绝对路径；远程来源只接受 http(s) URL。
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
    if !has_py_extension(&path) {
        return Err(format!(
            "Not a Python script (expected a .py file): {}",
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
                "Cannot derive a script name from {}\nHint: use a URL whose last path segment ends with .py",
                display_url(&url)
            )
        })?;
    if !has_py_name(name) {
        return Err(format!(
            "Not a Python script (expected a .py URL): {}",
            display_url(&url)
        ));
    }
    Ok(ScriptSource::Remote(url))
}

fn has_py_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
}

fn has_py_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".py")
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

fn command_for(key: &str, name: &str) -> String {
    let path = format!("${{{DEPS_DIR_VAR}}}/add/{key}/{name}");
    format!(
        "${{{PYTHON_VAR}}} {} ${{...args}}",
        crate::execution::quote::quote(&path)
    )
}

mod imp {
    use std::path::PathBuf;

    use serde_json::{Map, Value, json};

    use crate::deps::apply as deps_apply;
    use crate::deps::parse_deps;
    use crate::filecmd::io::edit;
    use crate::filecmd::special::config::channel;
    use crate::model::{Mode, PathLayout, Scope, build_file_key};
    use crate::resolve::deps_identity;

    use super::{
        AddArgs, command_for, dep_entry, derive_key, insert_dep, resolve_script, script_name,
        source_value, validate_key,
    };

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        parsed: AddArgs,
        layout: &PathLayout,
    ) -> Result<(PathBuf, String), String> {
        let source = resolve_script(&parsed.script)?;
        let name = script_name(&source)?;
        let key = match &parsed.key {
            Some(key) => {
                validate_key(key)?;
                key.clone()
            }
            None => derive_key(&name)?,
        };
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

        {
            let Value::Object(object) = &mut root else {
                return Err(format!("Not an alias file: {}", path.display()));
            };
            if object.contains_key(&key) {
                return Err(format!(
                    "Alias already exists: {key}\nHint: remove it first, or pass a different --as"
                ));
            }
            insert_dep(object, entry, &dest)?;
            let command = command_for(&key, &name);
            object.insert(key.clone(), node(&command, parsed.description.as_deref()));
        }

        edit::store_object(&path, &root)?;

        if let Err(err) =
            deps_apply::install_asset(&identity.dir, &identity.key, &dep, channel(layout))
        {
            return Err(format!(
                "{err}\nThe alias was added, but its script was not installed.\nHint: run `byk {} deps install`",
                build_file_key(stem, scope)
            ));
        }

        Ok((path, key))
    }

    fn node(command: &str, description: Option<&str>) -> Value {
        let mut node = Map::new();
        node.insert("$cmd".to_string(), Value::String(command.to_string()));
        node.insert(
            "$mode".to_string(),
            Value::String(Mode::Silent.as_str().to_string()),
        );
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
        let path = temp.path().join(name);
        fs::write(&path, "print('hi')\n").unwrap();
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
            "add script requires a .py file or URL"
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
        let command = command_for("hello", "hello.py");
        assert!(command.starts_with("${python} "), "{command}");
        assert!(command.ends_with(" ${...args}"), "{command}");
        assert!(
            command.contains("${deps_dir}/add/hello/hello.py"),
            "{command}"
        );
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
                .contains("expected a .py file")
        );
        assert!(
            resolve_script(temp.path().join("missing.py").to_str().unwrap())
                .unwrap_err()
                .contains("Script not found")
        );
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
