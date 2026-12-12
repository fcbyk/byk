//! `~/.byk/add.json`：`add` 装过什么、装到哪个文件。
//!
//! 形态是 `{ "<user>/<repo>/<key>": "<stem>" }`，脚本条目是 `{ "scripts/<key>": "scripts_<key>" }`。
//! 只存 stem 不存绝对路径——默认域的根被 `config` 改走后，账本仍然指向新根下的同名
//! 文件，与 tap 账本不记绝对路径同理。
//!
//! 读不出来就报错，绝不回退成空账本：空账本会让 `remove` 认为「什么都没装」，
//! 而一次写入就会把用户手写的条目全部抹掉。

use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Map, Value};

/// `add --scripts` 的账本前缀：完整写法是 `scripts/<key>`。
pub(super) const SCRIPT_SCOPE: &str = "scripts";

/// 读账本：缺文件是空的，读不懂是错误。
pub(super) fn read(path: &Path) -> Result<Map<String, Value>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("Failed to read {}: {}", path.display(), e)),
    };

    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err(not_an_object(path)),
        Err(e) => Err(format!(
            "Failed to parse {}: {e}\nHint: fix it by hand; byk will not overwrite a ledger it cannot read",
            path.display()
        )),
    }
}

fn not_an_object(path: &Path) -> String {
    format!(
        "{} must be a JSON object\nHint: fix it by hand; byk will not overwrite a ledger it cannot read",
        path.display()
    )
}

/// 原子写入；调用方负责给出完整的对象。
pub(super) fn write(path: &Path, object: &Map<String, Value>) -> Result<(), String> {
    crate::utils::json::write_object(path, object)
}

/// 三元组到文件 stem：`aaa/bb/hello` → `aaa_bb_hello`。
pub(super) fn stem_of(triple: &str) -> String {
    triple.replace('/', "_")
}

/// 账本里的一行；读不懂的值照样列出来，不然用户既看不见也删不掉它。
pub(super) fn entries(object: &Map<String, Value>) -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = object
        .iter()
        .map(|(triple, value)| {
            let stem = value.as_str().unwrap_or("?").to_string();
            (triple.clone(), stem)
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

/// 目标对应的条目：完整写法精确查，单 key 按条目末段匹配。
pub(super) fn select(object: &Map<String, Value>, target: &str) -> Result<String, String> {
    if target.contains('/') {
        if object.contains_key(target) {
            return Ok(target.to_string());
        }
        return match is_full_form(target) {
            true => Err(not_installed(target, object)),
            false => Err(shape_error(target)),
        };
    }

    match by_key(object, target).as_slice() {
        [] => Err(not_installed(target, object)),
        [single] => Ok((*single).to_string()),
        many => Err(ambiguous(target, many)),
    }
}

/// 完整写法有两种：tap 的 `user/repo/key`，或脚本的 `scripts/key`。
fn is_full_form(target: &str) -> bool {
    let parts: Vec<&str> = target.split('/').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return false;
    }
    match parts.len() {
        3 => true,
        2 => parts[0] == SCRIPT_SCOPE,
        _ => false,
    }
}

/// 单 key 的候选：末段同名即可，`_` 不会再让两个来源混成一个。
fn by_key<'a>(object: &'a Map<String, Value>, key: &str) -> Vec<&'a str> {
    let mut matches: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|triple| triple.rsplit('/').next() == Some(key))
        .collect();
    matches.sort_unstable();
    matches
}

/// 条目的文件 stem；值不是文件名时拒绝——拿它拼路径只会删错东西。
pub(super) fn stem_of_entry(
    path: &Path,
    object: &Map<String, Value>,
    triple: &str,
) -> Result<String, String> {
    let value = object
        .get(triple)
        .ok_or_else(|| not_installed(triple, object))?;
    match value
        .as_str()
        .filter(|stem| crate::resolve::validate_filename(stem))
    {
        Some(stem) => Ok(stem.to_string()),
        None => Err(format!(
            "Invalid entry in {}: {:?} must map to a file name\nHint: fix it by hand, then run `byk -c remove` again",
            path.display(),
            triple
        )),
    }
}

fn not_installed(target: &str, object: &Map<String, Value>) -> String {
    format!(
        "Not installed by add: {:?}\nInstalled: {}",
        target,
        keys(object)
    )
}

fn keys(object: &Map<String, Value>) -> String {
    if object.is_empty() {
        return "(none)".to_string();
    }
    entries(object)
        .into_iter()
        .map(|(triple, _)| triple)
        .collect::<Vec<_>>()
        .join(", ")
}

fn ambiguous(target: &str, matches: &[&str]) -> String {
    let mut message = format!("{:?} matches multiple entries. Use the full name:", target);
    for triple in matches {
        message.push_str(&format!("\n  {triple}"));
    }
    message
}

fn shape_error(target: &str) -> String {
    format!(
        "Target must be <user>/<repo>/<key> or scripts/<key>: {:?}\nHint: e.g. `byk -c remove aaa/bb/hello` or `byk -c remove scripts/hello`",
        target
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    fn ledger() -> Map<String, Value> {
        object(json!({
            "aaa/bb/hello": "aaa_bb_hello",
            "ccc/dd/hello": "ccc_dd_hello",
            "eee/ff/build": "eee_ff_build"
        }))
    }

    #[test]
    fn stems_join_the_triple_with_underscores() {
        assert_eq!(stem_of("aaa/bb/hello"), "aaa_bb_hello");
        assert_eq!(stem_of("a/b_c/d"), "a_b_c_d");
    }

    #[test]
    fn a_missing_ledger_reads_as_empty() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("add.json");

        assert!(read(&path).unwrap().is_empty());
    }

    #[test]
    fn a_broken_ledger_is_an_error_not_an_empty_one() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("add.json");
        fs::write(&path, "{not json").unwrap();

        let err = read(&path).unwrap_err();
        assert!(err.contains("Failed to parse"), "{err}");
        assert!(err.contains("will not overwrite"), "{err}");
    }

    #[test]
    fn a_ledger_that_is_not_an_object_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("add.json");
        fs::write(&path, "[]").unwrap();

        assert!(read(&path).unwrap_err().contains("must be a JSON object"));
    }

    #[test]
    fn a_full_triple_must_exist_exactly() {
        let ledger = ledger();

        assert_eq!(select(&ledger, "aaa/bb/hello").unwrap(), "aaa/bb/hello");
        let err = select(&ledger, "aaa/bb/nope").unwrap_err();
        assert!(err.starts_with("Not installed by add:"), "{err}");
        assert!(err.contains("aaa/bb/hello"), "{err}");
    }

    #[test]
    fn a_two_segment_target_is_a_shape_error() {
        let err = select(&ledger(), "aaa/bb").unwrap_err();

        assert!(
            err.starts_with("Target must be <user>/<repo>/<key> or scripts/<key>:"),
            "{err}"
        );
        assert!(
            select(&ledger(), "other/hello")
                .unwrap_err()
                .starts_with("Target must be"),
        );
    }

    #[test]
    fn scripts_key_is_a_full_form() {
        let ledger = object(json!({"scripts/hello": "scripts_hello"}));

        assert_eq!(select(&ledger, "scripts/hello").unwrap(), "scripts/hello");
        assert!(
            select(&ledger, "scripts/gone")
                .unwrap_err()
                .starts_with("Not installed by add:")
        );
        assert_eq!(select(&ledger, "hello").unwrap(), "scripts/hello");
    }

    #[test]
    fn a_script_key_can_be_ambiguous_with_a_tap_key() {
        let mut ledger = ledger();
        ledger.insert(
            "scripts/hello".to_string(),
            Value::String("scripts_hello".to_string()),
        );

        let err = select(&ledger, "hello").unwrap_err();

        assert!(err.contains("matches multiple entries"), "{err}");
        assert!(err.contains("  scripts/hello"), "{err}");
        assert!(err.contains("  aaa/bb/hello"), "{err}");
    }

    #[test]
    fn a_single_key_is_matched_by_the_last_segment() {
        assert_eq!(select(&ledger(), "build").unwrap(), "eee/ff/build");

        let err = select(&ledger(), "hello").unwrap_err();
        assert!(err.contains("matches multiple entries"), "{err}");
        assert!(err.contains("  aaa/bb/hello"), "{err}");
        assert!(err.contains("  ccc/dd/hello"), "{err}");
    }

    #[test]
    fn a_single_key_never_matches_across_segments() {
        let err = select(&ledger(), "bb").unwrap_err();

        assert!(err.starts_with("Not installed by add:"), "{err}");
    }

    #[test]
    fn entries_are_sorted_and_keep_values_that_cannot_be_read() {
        let entries = entries(&object(json!({
            "ccc/dd/x": "ccc_dd_x",
            "aaa/bb/x": 1
        })));

        assert_eq!(
            entries,
            vec![
                ("aaa/bb/x".to_string(), "?".to_string()),
                ("ccc/dd/x".to_string(), "ccc_dd_x".to_string()),
            ]
        );
    }

    #[test]
    fn an_entry_that_is_not_a_file_name_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("add.json");
        let ledger = object(json!({"aaa/bb/x": "a/b"}));

        let err = stem_of_entry(&path, &ledger, "aaa/bb/x").unwrap_err();
        assert!(err.starts_with("Invalid entry in"), "{err}");
    }
}
