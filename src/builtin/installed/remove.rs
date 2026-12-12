//! `byk -c remove`：查账本 + `destroy`（连带清依赖）+ 清账本。
//!
//! 只认账本：alias 里手工建的同名文件、别的来源装进来的文件，账本没有就一律不碰。
//! 账本有、文件却不在了（用户手工删过），也只清条目并给一行警告，不阻断。

use std::fs;
use std::io;

use crate::builtin::file::io::path::target_path;
use crate::builtin::file::verbs::destroy;
use crate::model::{DEFAULT_DOMAIN, PathLayout, Scope};

use super::ledger;

pub(super) fn run(target: &str, layout: &PathLayout) -> Result<(), String> {
    let ledger_path = layout.add_ledger_path();
    let mut object = ledger::read(&ledger_path)?;

    let triple = ledger::select(&object, target)?;
    let stem = ledger::stem_of_entry(&ledger_path, &object, &triple)?;
    let file = target_path(&layout.alias_dir(), &stem);

    match fs::symlink_metadata(&file) {
        Ok(_) => destroy_file(&stem, layout)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => eprintln!(
            "Warning: {} is missing; removed ledger entry only",
            file.display()
        ),
        Err(e) => return Err(format!("Failed to inspect {}: {}", file.display(), e)),
    }

    object.remove(&triple);
    ledger::write(&ledger_path, &object)
}

/// 走 `file destroy --yes`：待确认在账本这一层已经结束了，依赖目录由 destroy 连带清。
fn destroy_file(stem: &str, layout: &PathLayout) -> Result<(), String> {
    let scope = Scope::Named(DEFAULT_DOMAIN.to_string());
    let args = ["--yes".to_string()];

    match destroy::run(&scope, stem, &args, layout)? {
        destroy::Outcome::Removed { path, .. } => {
            eprintln!("Removed {}", path.display());
            Ok(())
        }
        // `--yes` 不弹提示，两个取消分支到不了；真到了也当作没删，别动账本。
        destroy::Outcome::Cancelled | destroy::Outcome::Mismatch => {
            Err(format!("Cancelled; {} was not removed", stem))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::{Map, Value};

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn write_ledger(layout: &PathLayout, object: &Map<String, Value>) {
        crate::utils::json::write_object(&layout.add_ledger_path(), object).unwrap();
    }

    /// 造一份「add 装过」的状态：alias 里的文件 + 账本条目。
    fn installed(layout: &PathLayout, triple: &str) -> std::path::PathBuf {
        let stem = ledger::stem_of(triple);
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let path = target_path(&layout.alias_dir(), &stem);
        fs::write(&path, r#"{"hello": "echo hi"}"#).unwrap();

        let mut object = Map::new();
        object.insert(triple.to_string(), Value::String(stem));
        write_ledger(layout, &object);
        path
    }

    fn ledger_of(layout: &PathLayout) -> Map<String, Value> {
        let value = crate::utils::json::read_value(&layout.add_ledger_path()).unwrap();
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn removes_the_file_and_the_ledger_entry() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = installed(&layout, "aaa/bb/hello");

        run("aaa/bb/hello", &layout).unwrap();

        assert!(!file.exists());
        assert!(ledger_of(&layout).is_empty());
    }

    #[test]
    fn a_single_key_finds_the_only_entry() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = installed(&layout, "aaa/bb/hello");

        run("hello", &layout).unwrap();

        assert!(!file.exists());
        assert!(ledger_of(&layout).is_empty());
    }

    #[test]
    fn an_ambiguous_key_asks_for_the_full_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let first = installed(&layout, "aaa/bb/hello");
        // 第二份：同一个 last key，另一个仓库
        let stem = ledger::stem_of("ccc/dd/hello");
        fs::write(target_path(&layout.alias_dir(), &stem), "{}").unwrap();
        let mut object = ledger_of(&layout);
        object.insert(
            "ccc/dd/hello".to_string(),
            Value::String("ccc_dd_hello".to_string()),
        );
        crate::utils::json::write_object(&layout.add_ledger_path(), &object).unwrap();

        let err = run("hello", &layout).unwrap_err();

        assert!(err.contains("matches multiple entries"), "{err}");
        assert!(first.exists(), "报错时不该动任何文件");
        assert_eq!(ledger_of(&layout).len(), 2);
    }

    #[test]
    fn a_hand_made_file_is_never_touched() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let manual = target_path(&layout.alias_dir(), "aaa_bb_hello");
        fs::write(&manual, r#"{"hello": "echo mine"}"#).unwrap();

        let err = run("aaa/bb/hello", &layout).unwrap_err();

        assert!(err.starts_with("Not installed by add:"), "{err}");
        assert!(manual.exists());
    }

    #[test]
    fn a_missing_file_only_clears_the_ledger() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = installed(&layout, "aaa/bb/hello");
        fs::remove_file(&file).unwrap();

        run("aaa/bb/hello", &layout).unwrap();

        assert!(ledger_of(&layout).is_empty());
    }

    #[test]
    fn the_dependency_directory_goes_with_the_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        installed(&layout, "aaa/bb/hello");
        let deps = layout.alias_dir().join(".byk_deps").join("aaa_bb_hello");
        fs::create_dir_all(&deps).unwrap();
        fs::write(deps.join("tool"), "x").unwrap();

        run("aaa/bb/hello", &layout).unwrap();

        assert!(!deps.exists());
    }

    #[test]
    fn a_broken_ledger_is_reported_before_anything_is_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = installed(&layout, "aaa/bb/hello");
        fs::write(layout.add_ledger_path(), "{not json").unwrap();

        let err = run("aaa/bb/hello", &layout).unwrap_err();

        assert!(err.contains("Failed to parse"), "{err}");
        assert!(file.exists());
    }
}
