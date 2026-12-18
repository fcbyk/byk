//! `link` 的入口参数解析。

use crate::i18n::tr;
use std::path::PathBuf;

use crate::model::PathLayout;
use crate::model::Scope;

pub(crate) use imp::content;

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(PathBuf, PathBuf), String> {
    imp::apply(scope, stem, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<&str, String> {
    let [spec] = args else {
        return Err(tr!("link takes exactly one target", "link 只接收一个目标").to_string());
    };
    Ok(spec)
}

mod imp {
    //! `link`：把当前文件改写为指向另一个别名文件的链接。

    use crate::i18n::trf;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use serde_json::Value;

    use crate::builtin::file::io::path::resolve_target;
    use crate::builtin::file::source;
    use crate::model::PathLayout;
    use crate::model::Scope;
    use crate::resolve::validate_filename;
    use crate::utils::path::canonical;
    use crate::utils::yaml;

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        spec: &str,
        layout: &PathLayout,
    ) -> Result<(PathBuf, PathBuf), String> {
        let target = source::resolve(spec, layout)?;
        // 限制目标也挡住了 `..` 造成的命名撞车。
        let target_stem = target
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".byk.json"));
        let Some(target_stem) = target_stem else {
            return Err(trf!(
                "Link target must be a *.byk.json file: {}",
                "链接目标必须是 *.byk.json 文件：{}",
                target.display()
            ));
        };
        if !validate_filename(target_stem) {
            return Err(trf!(
                "Link target has an invalid file name: {}",
                "链接目标的文件名无效：{}",
                target.display()
            ));
        }

        let path = resolve_target(scope, stem, layout)?;
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let prefix = scope.token();
                return Err(trf!(
                    "File not found: {}\nHint: create it with `byk -c file {}{} init --link {}`",
                    "文件不存在：{}\n提示：用 `byk -c file {}{} init --link {}` 创建它",
                    path.display(),
                    prefix,
                    stem,
                    spec
                ));
            }
            Err(e) => {
                return Err(trf!(
                    "Failed to inspect {}: {}",
                    "检查 {} 失败：{}",
                    path.display(),
                    e
                ));
            }
        };

        if metadata.file_type().is_symlink() {
            return Err(trf!(
                "Refusing to rewrite symlink: {}",
                "拒绝重写符号链接：{}",
                path.display()
            ));
        }
        if metadata.file_type().is_dir() {
            return Err(trf!(
                "Refusing to link directory: {}",
                "拒绝链接目录：{}",
                path.display()
            ));
        }

        let resolved = canonical(&path);
        if resolved == target {
            return Err(trf!(
                "Link cannot point to itself: {}",
                "链接不能指向自身：{}",
                path.display()
            ));
        }

        let current = yaml::read_value(&path)?;
        let convertible = matches!(&current, Value::String(_))
            || matches!(&current, Value::Object(map) if map.is_empty());
        if !convertible {
            return Err(trf!(
                "Not a link: {}\nHint: link overwrites a link file (a YAML string) or an empty `{{}}` file",
                "不是链接：{}\n提示：link 只改写链接文件（YAML 字符串）或空的 `{{}}` 文件",
                path.display()
            ));
        }

        let content = content(&target)?;
        yaml::write_text(&path, &content)?;

        Ok((path, target))
    }

    /// 生成链接文件内容：YAML 字符串标量。
    pub(crate) fn content(target: &Path) -> Result<String, String> {
        let spec = target.to_str().ok_or_else(|| {
            trf!(
                "Path is not valid UTF-8: {}",
                "路径不是有效的 UTF-8：{}",
                target.display()
            )
        })?;
        yaml::pretty_line(&Value::String(spec.to_string()))
            .map_err(|e| trf!("Failed to encode link: {}", "编码链接失败：{}", e))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn layout(temp: &tempfile::TempDir) -> PathLayout {
            PathLayout::from_dirs(
                temp.path().to_path_buf(),
                temp.path().join(".byk").join("alias"),
            )
        }

        fn object_file(dir: &Path, name: &str) -> PathBuf {
            let path = dir.join(name);
            fs::write(&path, r#"{"cmd": "echo hi"}"#).unwrap();
            path
        }

        fn spec(path: &Path) -> String {
            path.to_str().unwrap().to_string()
        }

        #[test]
        fn run_retargets_existing_link() {
            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let link_path = layout.alias_dir().join("tools.byk.json");
            fs::write(&link_path, r#""/old/tool.byk.json""#).unwrap();
            let target = object_file(temp.path(), "new.byk.json");

            let (path, linked) = apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&target),
                &layout,
            )
            .unwrap();

            assert_eq!(path, link_path);
            assert_eq!(linked, canonical(&target));
            let raw = fs::read_to_string(&link_path).unwrap();
            let spec: String = yaml::parse_str(&raw).unwrap();
            assert_eq!(spec, linked.to_str().unwrap().to_string());
        }

        #[test]
        fn run_converts_empty_object() {
            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let link_path = layout.alias_dir().join("tools.byk.json");
            fs::write(&link_path, "{}\n").unwrap();
            let target = object_file(temp.path(), "tool.byk.json");

            apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&target),
                &layout,
            )
            .unwrap();

            let raw = fs::read_to_string(&link_path).unwrap();
            let spec: Value = yaml::parse_str(&raw).unwrap();
            assert_eq!(
                spec.as_str(),
                crate::utils::path::canonical(&target).to_str()
            );
        }

        #[test]
        fn run_refuses_non_empty_object() {
            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let link_path = layout.alias_dir().join("tools.byk.json");
            fs::write(&link_path, r#"{"keep": "echo keep"}"#).unwrap();
            let target = object_file(temp.path(), "tool.byk.json");

            let err = apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&target),
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Not a link:"));
            assert_eq!(
                fs::read_to_string(&link_path).unwrap(),
                r#"{"keep": "echo keep"}"#
            );
        }

        #[test]
        fn run_refuses_targets_that_are_not_alias_files() {
            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let link_path = layout.alias_dir().join("tools.byk.json");
            fs::write(&link_path, "{}\n").unwrap();
            let target = object_file(temp.path(), "tool.json");

            let err = apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&target),
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Link target must be a *.byk.json file:"));
            assert_eq!(fs::read_to_string(&link_path).unwrap(), "{}\n");
        }

        #[test]
        fn run_missing_file_suggests_init() {
            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            let target = object_file(temp.path(), "tool.byk.json");

            let err = apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&target),
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("File not found:"));
            assert!(err.contains("byk -c file alias@tools init --link"), "{err}");
        }

        #[test]
        fn run_rejects_self_link() {
            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let link_path = layout.alias_dir().join("tools.byk.json");
            fs::write(&link_path, "{}\n").unwrap();

            let err = apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&link_path),
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Link cannot point to itself:"));
        }

        #[cfg(unix)]
        #[test]
        fn run_refuses_symlink() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            fs::write(&real, "{}\n").unwrap();
            let link_path = layout.alias_dir().join("tools.byk.json");
            symlink(&real, &link_path).unwrap();
            let target = object_file(temp.path(), "tool.byk.json");

            let err = apply(
                &Scope::Named("alias".into()),
                "tools",
                &spec(&target),
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Refusing to rewrite symlink:"));
            assert_eq!(fs::read_to_string(&real).unwrap(), "{}\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_target() {
        assert_eq!(parse_args(&["work@tool".to_string()]).unwrap(), "work@tool");
    }

    #[test]
    fn rejects_missing_and_extra_targets() {
        assert_eq!(
            parse_args(&[]).unwrap_err(),
            "link takes exactly one target"
        );
        assert_eq!(
            parse_args(&["a".to_string(), "b".to_string()]).unwrap_err(),
            "link takes exactly one target"
        );
    }
}
