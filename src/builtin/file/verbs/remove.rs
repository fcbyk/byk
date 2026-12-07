//! `remove` 的入口参数解析。

use std::path::PathBuf;

use crate::builtin::file::io::key;
use crate::model::PathLayout;
use crate::model::Scope;

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(PathBuf, String), String> {
    imp::apply(scope, stem, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<&str, String> {
    match args {
        [] => Err("remove requires an alias key".to_string()),
        [key] => {
            key::validate(key)?;
            Ok(key)
        }
        _ => Err("remove takes exactly one key".to_string()),
    }
}

mod imp {
    //! `remove`：删除当前文件中的一个别名或整个分组。
    //!
    //! 顶层 key 被删掉后，`$deps.files` 里 `owner` 指向它的条目一起删，并在本地
    //! 只做删除、不重新下载——不然频繁 add / remove 会留下再也对不上的资产。

    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    use serde_json::{Map, Value};

    use crate::builtin::file::io::edit;
    use crate::deps::apply::sync;
    use crate::deps::apply::{apply_removals, plan_removals};
    use crate::deps::parse_deps;
    use crate::model::PathLayout;
    use crate::model::Scope;
    use crate::model::build_file_key;
    use crate::resolve::{DepsIdentity, deps_identity, is_meta_object, is_meta_only};

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        key: &str,
        layout: &PathLayout,
    ) -> Result<(PathBuf, String), String> {
        let (path, mut root) = edit::load_object(scope, stem, layout, None, "remove")?;

        let stripped = {
            let Value::Object(object) = &mut root else {
                return Err(format!("Not an alias file: {}", path.display()));
            };
            let before = top_level_keys(object);
            let segments: Vec<&str> = key.split('.').collect();
            remove_in(object, &segments, key)?;
            let removed: HashSet<String> = before
                .difference(&top_level_keys(object))
                .cloned()
                .collect();
            strip_owned_entries(object, &removed)
        };

        // 先算差集再落盘：落点冲突这类错误应该在文件被改掉之前出现。
        let cleanup = prepare_cleanup(&root, &path, stripped)?;

        if let Value::Object(object) = &mut root {
            prune_empty_deps(object);
        }
        edit::store_object(&path, &root)?;

        if let Some((identity, inspection)) = cleanup {
            apply_removals(&identity.dir, &identity.key, &inspection).map_err(|err| {
                format!(
                    "{err}\nHint: run `byk {} deps install` to resync",
                    build_file_key(stem, scope)
                )
            })?;
        }

        Ok((path, key.to_string()))
    }

    /// 本文件的顶层别名 key；`$` 开头的元数据与非法值不算。
    fn top_level_keys(object: &Map<String, Value>) -> HashSet<String> {
        object
            .iter()
            .filter(|(key, value)| {
                !key.starts_with('$') && matches!(value, Value::String(_) | Value::Object(_))
            })
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// 删掉 `owner` 落在被移除顶层 key 里的依赖条目；返回删掉的条数。
    fn strip_owned_entries(object: &mut Map<String, Value>, removed: &HashSet<String>) -> usize {
        if removed.is_empty() {
            return 0;
        }
        let Some(deps) = object.get_mut("$deps").and_then(Value::as_object_mut) else {
            return 0;
        };
        let Some(files) = deps.get_mut("files").and_then(Value::as_array_mut) else {
            return 0;
        };

        let mut stripped = 0;
        files.retain(|item| {
            let keep = item
                .get("owner")
                .and_then(Value::as_str)
                .is_none_or(|owner| !removed.contains(owner));
            if !keep {
                stripped += 1;
            }
            keep
        });
        stripped
    }

    /// 只读一次清单、算好差集；真正删除留到 JSON 落盘之后。
    fn prepare_cleanup(
        root: &Value,
        path: &Path,
        stripped: usize,
    ) -> Result<Option<(DepsIdentity, sync::Inspection)>, String> {
        if stripped == 0 {
            return Ok(None);
        }
        let Some(value) = root.get("$deps") else {
            return Ok(None);
        };
        let mut decl = match parse_deps(value) {
            Ok(decl) => decl,
            Err(err) => {
                eprintln!("Warning: $deps is invalid ({err}); skipped the local cleanup");
                return Ok(None);
            }
        };
        decl.doc_dir = path.parent().map(Path::to_path_buf);

        let Some(identity) = deps_identity(path) else {
            return Ok(None);
        };
        let inspection = plan_removals(&identity.dir, &identity.key, &decl)?;
        Ok(inspection.map(|inspection| (identity, inspection)))
    }

    /// `$deps` 里没有内容时整段收掉，别留下空声明。
    fn prune_empty_deps(object: &mut Map<String, Value>) {
        let Some(deps) = object.get_mut("$deps").and_then(Value::as_object_mut) else {
            return;
        };
        if deps
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        {
            deps.remove("files");
        }
        let empty = deps.is_empty();
        if empty {
            object.remove("$deps");
        }
    }

    /// 返回当前对象在删除后是否已成为可剪掉的分组。
    fn remove_in(
        object: &mut Map<String, Value>,
        segments: &[&str],
        key: &str,
    ) -> Result<bool, String> {
        let (segment, rest) = segments
            .split_first()
            .expect("alias key has at least one segment");

        if rest.is_empty() {
            if object.remove(*segment).is_none() {
                return Err(format!("Alias not found: {}", key));
            }
            return Ok(prunable(object));
        }

        let child = match object.get_mut(*segment) {
            Some(Value::Object(child)) => child,
            Some(_) => return Err(format!("Cannot remove below non-object alias: {}", segment)),
            None => return Err(format!("Alias not found: {}", key)),
        };
        if remove_in(child, rest, key)? {
            object.remove(*segment);
        }
        Ok(prunable(object))
    }

    /// 没有别名值、只剩（或没有）`$` 元数据的对象视为空分组。
    fn prunable(object: &Map<String, Value>) -> bool {
        !is_meta_object(object) && is_meta_only(object)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
            PathLayout::from_dirs(
                temp.path().to_path_buf(),
                temp.path().join(".byk").join("alias"),
            )
        }

        fn prepare(layout: &PathLayout, content: &str) -> PathBuf {
            std::fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join("ops.byk.json");
            std::fs::write(&path, content).unwrap();
            path
        }

        fn read(path: &PathBuf) -> Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        }

        fn run_ok(layout: &PathLayout, values: &[&str]) -> Value {
            apply(&Scope::Named("alias".into()), "ops", values[0], layout).unwrap();
            read(&layout.alias_dir().join("ops.byk.json"))
        }

        #[test]
        fn strips_owned_entries_and_keeps_shared_ones() {
            let mut value = json!({
                "$deps": {"files": [
                    {"src": "a", "owner": "web"},
                    {"src": "b"},
                    {"src": "c", "owner": "build"}
                ]}
            });
            let removed: HashSet<String> = ["web".to_string()].into_iter().collect();
            let Value::Object(object) = &mut value else {
                panic!("expected an object");
            };

            assert_eq!(strip_owned_entries(object, &removed), 1);
            assert_eq!(
                object["$deps"]["files"],
                json!([{"src": "b"}, {"src": "c", "owner": "build"}])
            );
        }

        #[test]
        fn removes_leaf_alias() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"{"build":"echo hi","test":"echo test"}"#);

            let value = run_ok(&layout, &["build"]);

            assert_eq!(value, json!({"test": "echo test"}));
        }

        #[test]
        fn removes_nested_alias_and_prunes_empty_group() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"{"web":{"deploy":"echo hi"}}"#);

            let value = run_ok(&layout, &["web.deploy"]);

            assert_eq!(value, json!({}));
        }

        #[test]
        fn prunes_group_metadata_with_empty_group() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"{"web":{"$cwd":".","deploy":"echo hi"}}"#);

            let value = run_ok(&layout, &["web.deploy"]);

            assert_eq!(value, json!({}));
        }

        #[test]
        fn keeps_parent_with_command() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"{"web":{"$cmd":"echo web","deploy":"echo hi"}}"#);

            let value = run_ok(&layout, &["web.deploy"]);

            assert_eq!(value, json!({"web": {"$cmd": "echo web"}}));
        }

        #[test]
        fn removes_whole_group() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(
                &layout,
                r#"{"web":{"$cwd":".","deploy":"echo hi","test":"echo test"},"build":"echo build"}"#,
            );

            let value = run_ok(&layout, &["web"]);

            assert_eq!(value, json!({"build": "echo build"}));
        }

        #[test]
        fn removes_alias_object_with_metadata() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(
                &layout,
                r#"{"build":{"$cmd":"echo hi","$desc":"keep"},"test":"echo test"}"#,
            );

            let value = run_ok(&layout, &["build"]);

            assert_eq!(value, json!({"test": "echo test"}));
        }

        #[test]
        fn missing_alias_errors() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "{}");

            let err = apply(&Scope::Named("alias".into()), "ops", "build", &layout).unwrap_err();

            assert_eq!(err, "Alias not found: build");
        }

        #[test]
        fn missing_intermediate_errors() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "{}");

            let err =
                apply(&Scope::Named("alias".into()), "ops", "web.deploy", &layout).unwrap_err();

            assert_eq!(err, "Alias not found: web.deploy");
        }

        #[test]
        fn refuses_to_traverse_non_object() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"{"web":"echo hi"}"#);

            let err =
                apply(&Scope::Named("alias".into()), "ops", "web.deploy", &layout).unwrap_err();

            assert_eq!(err, "Cannot remove below non-object alias: web");
        }

        #[test]
        fn refuses_link_file() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"["shared.byk.json"]"#);

            let err = apply(&Scope::Named("alias".into()), "ops", "build", &layout).unwrap_err();

            assert!(err.starts_with("Cannot remove aliases in a link file:"));
        }

        #[test]
        fn missing_file_has_no_init_hint() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);

            let err = apply(&Scope::Named("alias".into()), "ops", "build", &layout).unwrap_err();

            assert!(err.starts_with("File not found:"));
            assert!(!err.contains("Hint:"));
        }

        #[test]
        fn rejects_invalid_json() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = prepare(&layout, "{not json");

            let err = apply(&Scope::Named("alias".into()), "ops", "build", &layout).unwrap_err();

            assert!(err.starts_with("Failed to parse"));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
        }

        #[cfg(unix)]
        #[test]
        fn refuses_symlink() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            std::fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            std::fs::write(&real, "{}").unwrap();
            let link = layout.alias_dir().join("ops.byk.json");
            symlink(&real, &link).unwrap();

            let err = apply(&Scope::Named("alias".into()), "ops", "build", &layout).unwrap_err();

            assert!(err.starts_with("Refusing to rewrite symlink:"));
            assert_eq!(std::fs::read_to_string(&real).unwrap(), "{}");
        }

        #[test]
        fn refuses_directory() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            std::fs::create_dir_all(layout.alias_dir().join("ops.byk.json")).unwrap();

            let err = apply(&Scope::Named("alias".into()), "ops", "build", &layout).unwrap_err();

            assert!(err.starts_with("Refusing to edit directory:"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_key() {
        assert_eq!(
            parse_args(&["web.deploy".to_string()]).unwrap(),
            "web.deploy"
        );
    }

    #[test]
    fn rejects_missing_and_extra_keys() {
        assert_eq!(parse_args(&[]).unwrap_err(), "remove requires an alias key");
        assert_eq!(
            parse_args(&["a".to_string(), "b".to_string()]).unwrap_err(),
            "remove takes exactly one key"
        );
    }

    #[test]
    fn rejects_metadata_key_with_unset_hint() {
        let err = parse_args(&["web.$cwd".to_string()]).unwrap_err();
        assert!(err.contains("is a metadata field"));
        assert!(err.contains("--unset"));
    }
}
