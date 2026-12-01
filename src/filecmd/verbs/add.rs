//! `add`：把本地资源登记为当前文件的一个别名。
//!
//! v1 只有 `add script`：不复制、不声明依赖，直接把绝对路径写进一个 Python 命令。
//! 源文件因此必须留在原处，移动或删除后别名会失效。

use std::path::{Path, PathBuf};

use crate::filecmd::spec::add_subcommand_names;
use crate::model::{PathLayout, Scope};
use crate::resolve::{PYTHON_VAR, validate_filename};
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
            "--description" => set_text(
                &mut description,
                "--description",
                next_value(&mut rest, "--description")?,
            )?,
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("Unknown option: {other}"));
            }
            other => {
                if script.replace(other.to_string()).is_some() {
                    return Err("add script takes exactly one file".to_string());
                }
            }
        }
    }

    let script = script.ok_or_else(|| "add script requires a .py file".to_string())?;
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

/// 源路径只接受 `.py` 文件，并冻结成绝对路径。
///
/// 含 `{` / `}` 的路径会被执行期的占位符扫描当成模板，必须在落盘前拒绝。
fn resolve_script(raw: &str) -> Result<String, String> {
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
        .ok_or_else(|| format!("Script path is not valid UTF-8: {}", path.display()))?
        .to_string();
    if text.contains('{') || text.contains('}') {
        return Err(format!(
            "Script path contains a brace, which byk treats as placeholder syntax: {text}\nHint: move the script to a path without braces"
        ));
    }
    Ok(text)
}

fn has_py_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
}

fn derive_key(script: &str) -> Result<String, String> {
    let stem = Path::new(script)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    if stem.is_empty() || stem.starts_with('-') || !validate_filename(stem) {
        return Err(format!(
            "Cannot derive an alias key from {script:?}\nHint: pass --as <key>; keys allow letters, digits, '-' and '_'"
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
    Ok(())
}

fn command_for(script: &str) -> String {
    format!(
        "${{{PYTHON_VAR}}} {} ${{...args}}",
        crate::execution::quote::quote(script)
    )
}

mod imp {
    use std::path::PathBuf;

    use serde_json::{Map, Value};

    use crate::filecmd::io::edit;
    use crate::model::{Mode, PathLayout, Scope};

    use super::{AddArgs, command_for, derive_key, resolve_script, validate_key};

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        parsed: AddArgs,
        layout: &PathLayout,
    ) -> Result<(PathBuf, String), String> {
        let script = resolve_script(&parsed.script)?;
        let key = match &parsed.key {
            Some(key) => {
                validate_key(key)?;
                key.clone()
            }
            None => derive_key(&script)?,
        };
        let command = command_for(&script);
        let hint = Some(format!(
            "Hint: create it with {}{} init",
            scope.token(),
            stem
        ));

        edit::object(scope, stem, layout, hint, "add", |object| {
            if object.contains_key(&key) {
                return Err(format!(
                    "Alias already exists: {key}\nHint: remove it first, or pass a different --as"
                ));
            }
            object.insert(key.clone(), node(&command, parsed.description.as_deref()));
            Ok(key.clone())
        })
    }

    fn node(command: &str, description: Option<&str>) -> Value {
        let mut node = Map::new();
        node.insert("$cmd".to_string(), Value::String(command.to_string()));
        node.insert(
            "$mode".to_string(),
            Value::String(Mode::Silent.as_str().to_string()),
        );
        if let Some(description) = description {
            node.insert(
                "$description".to_string(),
                Value::String(description.to_string()),
            );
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
            "script",
            "--as",
            "hello",
            "./x.py",
            "--description",
            "desc",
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
            "add script requires a .py file"
        );
        assert_eq!(
            parse_args(&args(&["script", "a.py", "b.py"])).unwrap_err(),
            "add script takes exactly one file"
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
    fn command_uses_python_and_forwards_args() {
        let command = command_for("/tmp/x.py");
        assert!(command.starts_with("${python} "), "{command}");
        assert!(command.ends_with(" ${...args}"), "{command}");
        assert!(command.contains("/tmp/x.py"), "{command}");
    }

    #[test]
    fn derives_the_key_from_the_file_stem() {
        assert_eq!(derive_key("/tmp/hello.py").unwrap(), "hello");
        assert_eq!(derive_key("/tmp/中文.py").unwrap(), "中文");
        assert!(derive_key("/tmp/a.b.py").is_err());
        assert!(derive_key("/tmp/.py").is_err());
    }

    #[test]
    fn validates_keys_as_single_path_segments() {
        assert!(validate_key("hello").is_ok());
        assert!(validate_key("中文").is_ok());
        for bad in ["", "-x", "a.b", "a@b", "a b", "a/b", "$x"] {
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
        assert!(command.contains(&source.file_name().unwrap().to_string_lossy()[..]));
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
                "--description",
                "Run it",
            ]),
            &layout,
        )
        .unwrap();

        let value = read(&path);
        assert_eq!(value["keep"], json!("echo keep"));
        assert_eq!(value["run"]["$description"], json!("Run it"));
        assert_eq!(value["run"]["$mode"], json!("silent"));
        assert!(
            value["run"]["$cmd"]
                .as_str()
                .unwrap()
                .starts_with("${python} ")
        );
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
