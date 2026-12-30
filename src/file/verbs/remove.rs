//! `remove` 的入口参数解析。

use std::path::PathBuf;

use crate::file::io::key;
use crate::file::io::path::Target;
use crate::i18n::tr;
use crate::model::PathLayout;

pub(crate) fn run(
    target: &Target,
    args: &[String],
    layout: &PathLayout,
) -> Result<(PathBuf, String), String> {
    imp::apply(target, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<&str, String> {
    match args {
        [] => Err(tr!("remove requires an alias key", "remove 需要一个别名 key").to_string()),
        [key] => {
            key::validate(key)?;
            Ok(key)
        }
        _ => Err(tr!("remove takes exactly one key", "remove 只接收一个 key").to_string()),
    }
}

mod imp {
    //! `remove`：删除当前文件中的一个别名或整个分组。

    use crate::i18n::trf;
    use std::path::PathBuf;

    use serde_json::{Map, Value};

    use crate::file::io::edit;
    use crate::file::io::path::Target;
    use crate::model::PathLayout;
    use crate::resolve::{is_meta_object, is_meta_only};

    pub(crate) fn apply(
        target: &Target,
        key: &str,
        _layout: &PathLayout,
    ) -> Result<(PathBuf, String), String> {
        let (path, mut root) = edit::load_object(target, None, "remove")?;

        {
            let Value::Object(object) = &mut root else {
                return Err(trf!(
                    "Not an alias file: {}",
                    "不是别名文件：{}",
                    path.display()
                ));
            };
            let segments: Vec<&str> = key.split('.').collect();
            remove_in(object, &segments, key)?;
        }

        edit::store_object(&path, &root)?;
        Ok((path, key.to_string()))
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
                return Err(trf!("Alias not found: {}", "找不到别名：{}", key));
            }
            return Ok(prunable(object));
        }

        let child = match object.get_mut(*segment) {
            Some(Value::Object(child)) => child,
            Some(_) => {
                return Err(trf!(
                    "Cannot remove below non-object alias: {}",
                    "无法在非对象别名下移除：{}",
                    segment
                ));
            }
            None => return Err(trf!("Alias not found: {}", "找不到别名：{}", key)),
        };
        if remove_in(child, rest, key)? {
            object.remove(*segment);
        }
        Ok(prunable(object))
    }

    /// 没有别名值、只剩（或没有）`--` 元数据的对象视为空分组。
    fn prunable(object: &Map<String, Value>) -> bool {
        !is_meta_object(object) && is_meta_only(object)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::file::scope::Scope;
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
            apply(
                &Target::for_scope(layout, Scope::Alias, "ops"),
                values[0],
                layout,
            )
            .unwrap();
            read(&layout.alias_dir().join("ops.byk.json"))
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
            prepare(&layout, r#"{"web":{"--cwd":".","deploy":"echo hi"}}"#);

            let value = run_ok(&layout, &["web.deploy"]);

            assert_eq!(value, json!({}));
        }

        #[test]
        fn keeps_parent_with_command() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(
                &layout,
                r#"{"web":{"--cmd":"echo web","deploy":"echo hi"}}"#,
            );

            let value = run_ok(&layout, &["web.deploy"]);

            assert_eq!(value, json!({"web": {"--cmd": "echo web"}}));
        }

        #[test]
        fn removes_whole_group() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(
                &layout,
                r#"{"web":{"--cwd":".","deploy":"echo hi","test":"echo test"},"build":"echo build"}"#,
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
                r#"{"build":{"--cmd":"echo hi","--desc":"keep"},"test":"echo test"}"#,
            );

            let value = run_ok(&layout, &["build"]);

            assert_eq!(value, json!({"test": "echo test"}));
        }

        #[test]
        fn missing_alias_errors() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "{}");

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "build",
                &layout,
            )
            .unwrap_err();

            assert_eq!(err, "Alias not found: build");
        }

        #[test]
        fn missing_intermediate_errors() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "{}");

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "web.deploy",
                &layout,
            )
            .unwrap_err();

            assert_eq!(err, "Alias not found: web.deploy");
        }

        #[test]
        fn refuses_to_traverse_non_object() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#"{"web":"echo hi"}"#);

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "web.deploy",
                &layout,
            )
            .unwrap_err();

            assert_eq!(err, "Cannot remove below non-object alias: web");
        }

        #[test]
        fn refuses_link_file() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, r#""shared.byk.json""#);

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "build",
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Cannot remove aliases in a link file:"));
        }

        #[test]
        fn missing_file_has_no_init_hint() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "build",
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("File not found:"));
            assert!(!err.contains("Hint:"));
        }

        #[test]
        fn rejects_invalid_json() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = prepare(&layout, "{not json");

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "build",
                &layout,
            )
            .unwrap_err();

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

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "build",
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Refusing to rewrite symlink:"));
            assert_eq!(std::fs::read_to_string(&real).unwrap(), "{}");
        }

        #[test]
        fn refuses_directory() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            std::fs::create_dir_all(layout.alias_dir().join("ops.byk.json")).unwrap();

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                "build",
                &layout,
            )
            .unwrap_err();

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
    fn rejects_reserved_metadata_names() {
        let err = parse_args(&["web.--cwd".to_string()]).unwrap_err();
        assert!(err.contains("reserved metadata"));
    }
}
