//! `trust` / `untrust`：改写文件根的 `--untrust` 标记。

use std::path::PathBuf;

use serde_json::Value;

use crate::i18n::{Lang, current, tr, trf};
use crate::model::{PathLayout, Scope};
use crate::resolve::parse_untrust;

#[derive(Debug)]
pub(crate) enum Outcome {
    Trusted(PathBuf),
    AlreadyTrusted(PathBuf),
    Untrusted(PathBuf),
    AlreadyUntrusted(PathBuf),
    Cancelled,
    Mismatch,
}

pub(crate) fn run_trust(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<Outcome, String> {
    let yes = match args {
        [] => false,
        [flag] if flag == "--yes" => true,
        _ => {
            return Err(tr!("trust accepts only --yes", "trust 只接受 --yes").to_string());
        }
    };
    apply_trust(scope, stem, yes, layout)
}

pub(crate) fn run_untrust(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<Outcome, String> {
    if !args.is_empty() {
        return Err(tr!("untrust takes no arguments", "untrust 不接受参数").to_string());
    }
    apply_untrust(scope, stem, layout)
}

fn apply_trust(
    scope: &Scope,
    stem: &str,
    yes: bool,
    layout: &PathLayout,
) -> Result<Outcome, String> {
    use crate::file::io::edit;
    use crate::file::prompt;
    use crate::file::prompt::Confirmation;

    let (path, mut root) = edit::load_object(scope, stem, layout, None, "trust")?;
    let untrusted = root
        .as_object()
        .and_then(|object| object.get("--untrust"))
        .is_some_and(parse_untrust);
    if !untrusted {
        return Ok(Outcome::AlreadyTrusted(path));
    }

    if !yes {
        prompt::require_tty(&path, "trust")?;
        let note = describe(&root);
        let title = tr!(
            "This file is marked untrusted. Trust it and restore its own --mode:",
            "此文件被标记为不可信。信任它并恢复它自带的 --mode："
        );
        match prompt::confirm(&path, stem, title, Some(&note))? {
            Confirmation::Confirmed => {}
            Confirmation::Cancelled => return Ok(Outcome::Cancelled),
            Confirmation::Mismatch => return Ok(Outcome::Mismatch),
        }
    }

    if let Some(object) = root.as_object_mut() {
        object.remove("--untrust");
    }
    edit::store_object(&path, &root)?;
    Ok(Outcome::Trusted(path))
}

fn apply_untrust(scope: &Scope, stem: &str, layout: &PathLayout) -> Result<Outcome, String> {
    use crate::file::io::edit;

    let (path, mut root) = edit::load_object(scope, stem, layout, None, "untrust")?;
    let already = root
        .as_object()
        .and_then(|object| object.get("--untrust"))
        .is_some_and(parse_untrust);
    if already {
        return Ok(Outcome::AlreadyUntrusted(path));
    }

    if let Some(object) = root.as_object_mut() {
        object.insert("--untrust".to_string(), Value::Bool(true));
    }
    edit::store_object(&path, &root)?;
    Ok(Outcome::Untrusted(path))
}

/// `.trust` 确认前的摘要：列出别名命令与危险元数据，供用户核实内容。
fn describe(root: &Value) -> String {
    let mut lines = Vec::new();
    if let Some(object) = root.as_object() {
        let mut aliases = Vec::new();
        collect_aliases(object, "", &mut aliases);
        if aliases.is_empty() {
            lines.push(tr!("(no aliases)", "（没有别名）").to_string());
        } else {
            let total = aliases.len();
            aliases.truncate(20);
            lines.extend(aliases);
            if total > 20 {
                lines.push(trf!("... and {} more", "……还有 {} 个", total - 20));
            }
        }
        for key in ["--cwd", "--mode", "--paths", "--private"] {
            if let Some(value) = object.get(key) {
                lines.push(format!("{key}: {}", compact(value)));
            }
        }
    }
    lines.join("\n  ")
}

fn collect_aliases(object: &serde_json::Map<String, Value>, prefix: &str, out: &mut Vec<String>) {
    for (key, value) in object {
        if crate::resolve::is_metadata_key(key)
            || key.contains('@')
            || key.contains('.')
            || key.contains(' ')
        {
            continue;
        }
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            Value::String(command) => out.push(format!("{path} = {}", clip(command))),
            Value::Array(_) if crate::resolve::is_command_array(value) => {
                out.push(format!("{path} = {}", clip(&compact(value))));
            }
            Value::Object(inner) => {
                if let Some(command) = inner.get("--cmd") {
                    let rendered = match command {
                        Value::String(text) => text.clone(),
                        other => compact(other),
                    };
                    out.push(format!("{path} = {}", clip(&rendered)));
                }
                collect_aliases(inner, &path, out);
            }
            _ => {}
        }
    }
}

fn compact(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn clip(text: &str) -> String {
    const LIMIT: usize = 60;
    let mut chars = text.chars();
    let shortened: String = chars.by_ref().take(LIMIT).collect();
    if chars.next().is_some() {
        match current() {
            Lang::Zh => format!("{shortened}…"),
            Lang::En => format!("{shortened}..."),
        }
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(
            temp.path().to_path_buf(),
            temp.path().join(".fcbyk").join("alias"),
        )
    }

    fn prepare(layout: &PathLayout, content: &str) -> PathBuf {
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let path = layout.alias_dir().join("ops.byk.json");
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn trust_removes_the_untrust_mark() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, r#"{"--untrust": true, "build": "echo build"}"#);

        let outcome = run_trust(&Scope::Alias, "ops", &["--yes".to_string()], &layout).unwrap();

        assert!(matches!(outcome, Outcome::Trusted(p) if p == path));
        assert_eq!(
            serde_json::from_str::<Value>(&fs::read_to_string(&path).unwrap()).unwrap(),
            serde_json::json!({"build": "echo build"})
        );
    }

    #[test]
    fn trust_on_a_trusted_file_is_a_no_op() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, r#"{"build": "echo build"}"#);
        let before = fs::read_to_string(&path).unwrap();

        let outcome = run_trust(&Scope::Alias, "ops", &["--yes".to_string()], &layout).unwrap();

        assert!(matches!(outcome, Outcome::AlreadyTrusted(p) if p == path));
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn trust_requires_confirmation_without_yes() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, r#"{"--untrust": true, "run": "echo hi"}"#);

        let err = crate::file::prompt::test_support::with_non_tty(|| {
            run_trust(&Scope::Alias, "ops", &[], &layout).unwrap_err()
        });

        assert!(err.contains("--yes"), "{err}");
        assert!(fs::read_to_string(&path).unwrap().contains("--untrust"));
    }

    #[test]
    fn untrust_writes_the_mark() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, r#"{"build": "echo build"}"#);

        let outcome = run_untrust(&Scope::Alias, "ops", &[], &layout).unwrap();

        assert!(matches!(outcome, Outcome::Untrusted(p) if p == path));
        assert_eq!(
            serde_json::from_str::<Value>(&fs::read_to_string(&path).unwrap()).unwrap(),
            serde_json::json!({"--untrust": true, "build": "echo build"})
        );
    }

    #[test]
    fn untrust_is_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let path = prepare(&layout, r#"{"--untrust": true}"#);

        let outcome = run_untrust(&Scope::Alias, "ops", &[], &layout).unwrap();

        assert!(matches!(outcome, Outcome::AlreadyUntrusted(p) if p == path));
    }

    #[test]
    fn describe_lists_aliases_and_settings() {
        let root: Value = serde_json::from_str(
            r#"{"--untrust":true,"--cwd":"/app","dev":{"build":"cargo build"},"run":"sh ./x.sh"}"#,
        )
        .unwrap();
        let text = describe(&root);
        assert!(text.contains("dev.build = cargo build"), "{text}");
        assert!(text.contains("run = sh ./x.sh"), "{text}");
        assert!(text.contains("--cwd: /app"), "{text}");
    }
}
