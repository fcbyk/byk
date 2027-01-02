//! `rename` 的入口参数解析。

use std::path::PathBuf;

use crate::i18n::tr;
use crate::model::{PathLayout, Scope};
use crate::resolve::invalid_stem_message;
use crate::resolve::validate_filename;

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(PathBuf, PathBuf, bool, Option<PathBuf>), String> {
    imp::apply(scope, stem, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<&str, String> {
    let [new_stem] = args else {
        return Err(tr!("rename takes exactly one argument", "rename 只接收一个参数").to_string());
    };
    if !validate_filename(new_stem) {
        return Err(invalid_stem_message(new_stem));
    }
    Ok(new_stem)
}

mod imp {
    //! `rename`：重命名别名文件。

    use crate::i18n::trf;
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use crate::file::io::path::{not_found_message, resolve_target};
    use crate::file::io::summary::{self, ContentSummary};
    use crate::model::PathLayout;
    use crate::model::Scope;
    use crate::resolve::deps_dir;

    /// 返回 `(旧路径, 新路径, 是否是单链接文件, 被搬走的依赖目录)`；
    /// 链接文件的依赖属于目标，不跟着搬。
    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        new_stem: &str,
        layout: &PathLayout,
    ) -> Result<(PathBuf, PathBuf, bool, Option<PathBuf>), String> {
        let from = resolve_target(scope, stem, layout)?;
        let metadata = match fs::symlink_metadata(&from) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(not_found_message(scope, stem, &from, layout, "rename"));
            }
            Err(e) => {
                return Err(trf!(
                    "Failed to inspect {}: {}",
                    "检查 {} 失败：{}",
                    from.display(),
                    e
                ));
            }
        };
        if metadata.file_type().is_dir() {
            return Err(trf!(
                "Refusing to rename directory: {}",
                "拒绝重命名目录：{}",
                from.display()
            ));
        }

        let to = resolve_target(scope, new_stem, layout)?;
        if from == to {
            return Err(trf!(
                "Source and target are the same: {}",
                "源与目标相同：{}",
                from.display()
            ));
        }
        if fs::symlink_metadata(&to).is_ok() {
            return Err(trf!(
                "Target already exists: {}",
                "目标已存在：{}",
                to.display()
            ));
        }

        let link = matches!(summary::summarize(&from), ContentSummary::Link);
        // 链接文件（符号链接或 JSON 链接）的依赖属于目标，不跟着搬。
        let symlink = metadata.file_type().is_symlink();
        let has_deps = !link && !symlink;
        let old_deps = has_deps
            .then(|| deps_dir(&from))
            .flatten()
            .filter(|path| fs::symlink_metadata(path).is_ok());
        let new_deps = has_deps.then(|| deps_dir(&to)).flatten();

        if let Some(new_deps) = &new_deps
            && old_deps.is_some()
            && fs::symlink_metadata(new_deps).is_ok()
        {
            return Err(trf!(
                "Dependency directory already exists: {}",
                "依赖目录已存在：{}",
                new_deps.display()
            ));
        }

        fs::rename(&from, &to).map_err(|e| {
            trf!(
                "Failed to rename {} to {}: {}",
                "重命名 {} 为 {} 失败：{}",
                from.display(),
                to.display(),
                e
            )
        })?;

        let mut moved_deps = None;
        if let (Some(old_deps), Some(new_deps)) = (&old_deps, &new_deps) {
            fs::rename(old_deps, new_deps).map_err(|e| {
                trf!(
                    "Failed to move {} to {}: {}",
                    "移动 {} 到 {} 失败：{}",
                    old_deps.display(),
                    new_deps.display(),
                    e
                )
            })?;
            moved_deps = Some(new_deps.clone());
        }

        Ok((from, to, link, moved_deps))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
            PathLayout::from_dirs(
                temp.path().to_path_buf(),
                temp.path().join(".fcbyk").join("alias"),
            )
        }

        fn prepare(layout: &PathLayout, stem: &str) -> PathBuf {
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join(format!("{}.byk.json", stem));
            fs::write(&path, "{}").unwrap();
            path
        }

        #[test]
        fn renames_file() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let from = prepare(&layout, "ops");

            let (renamed_from, renamed_to, link, deps) =
                apply(&Scope::Alias, "ops", "new", &layout).unwrap();

            assert!(!link);
            assert_eq!(deps, None);
            assert_eq!(renamed_from, from);
            assert_eq!(renamed_to, layout.alias_dir().join("new.byk.json"));
            assert!(fs::symlink_metadata(&from).is_err());
            assert!(renamed_to.exists());
        }

        #[test]
        fn renames_to_anonymous() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "ops");

            let (_, to, _, deps) = apply(&Scope::Alias, "ops", "", &layout).unwrap();

            assert_eq!(deps, None);
            assert_eq!(to, layout.alias_dir().join(".byk.json"));
            assert!(to.exists());
        }

        #[test]
        fn renames_the_deps_directory_too() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "ops");
            let old_deps = layout.alias_dir().join(".byk_deps").join("ops");
            fs::create_dir_all(&old_deps).unwrap();
            fs::write(old_deps.join("marker"), "x").unwrap();

            let (_, _, _, new_deps) = apply(&Scope::Alias, "ops", "new", &layout).unwrap();
            let new_deps = new_deps.expect("deps directory should have moved");

            assert_eq!(new_deps, layout.alias_dir().join(".byk_deps").join("new"));
            assert!(!old_deps.exists());
            assert!(new_deps.join("marker").exists());
        }

        #[test]
        fn rejects_when_the_new_deps_directory_exists() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "ops");
            fs::create_dir_all(layout.alias_dir().join(".byk_deps").join("ops")).unwrap();
            fs::create_dir_all(layout.alias_dir().join(".byk_deps").join("new")).unwrap();

            let err = apply(&Scope::Alias, "ops", "new", &layout).unwrap_err();

            assert!(err.starts_with("Dependency directory already exists:"));
            // 文件原地不动
            assert!(layout.alias_dir().join("ops.byk.json").exists());
            assert!(!layout.alias_dir().join("new.byk.json").exists());
        }

        #[test]
        fn rejects_missing_source() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);

            let err = apply(&Scope::Alias, "ops", "new", &layout).unwrap_err();

            assert!(err.starts_with("File not found:"));
        }

        #[test]
        fn rejects_existing_target() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let from = prepare(&layout, "ops");
            let to = prepare(&layout, "new");

            let err = apply(&Scope::Alias, "ops", "new", &layout).unwrap_err();

            assert!(err.starts_with("Target already exists:"));
            assert!(from.exists());
            assert!(to.exists());
        }

        #[test]
        fn rejects_same_source_and_target() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            prepare(&layout, "ops");

            let err = apply(&Scope::Alias, "ops", "ops", &layout).unwrap_err();

            assert!(err.starts_with("Source and target are the same:"));
        }

        #[test]
        fn rejects_directory_source() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = layout.alias_dir().join("ops.byk.json");
            fs::create_dir_all(&path).unwrap();

            let err = apply(&Scope::Alias, "ops", "new", &layout).unwrap_err();

            assert!(err.starts_with("Refusing to rename directory:"));
            assert!(path.is_dir());
        }

        #[cfg(unix)]
        #[test]
        fn renames_symlink_itself() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            fs::write(&real, "{}").unwrap();
            let link = layout.alias_dir().join("ops.byk.json");
            symlink(&real, &link).unwrap();

            let (_, to, _, deps) = apply(&Scope::Alias, "ops", "new", &layout).unwrap();

            assert_eq!(deps, None);
            assert!(fs::symlink_metadata(&link).is_err());
            assert!(fs::symlink_metadata(&to).unwrap().file_type().is_symlink());
            assert_eq!(fs::read_link(&to).unwrap(), real);
            assert!(real.exists());
        }

        #[cfg(unix)]
        #[test]
        fn symlink_deps_belong_to_the_target_and_stay() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            fs::write(&real, "{}").unwrap();
            let link = layout.alias_dir().join("ops.byk.json");
            symlink(&real, &link).unwrap();
            let deps_path = layout.alias_dir().join(".byk_deps").join("ops");
            fs::create_dir_all(&deps_path).unwrap();

            let (_, _, _, deps) = apply(&Scope::Alias, "ops", "new", &layout).unwrap();

            // 依赖目录不动；链接本身改名，目标文件不动
            assert_eq!(deps, None);
            assert!(deps_path.exists());
            let new_link = layout.alias_dir().join("new.byk.json");
            assert!(
                fs::symlink_metadata(&new_link)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
        }

        #[cfg(unix)]
        #[test]
        fn rejects_dangling_symlink_target() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let from = prepare(&layout, "ops");
            let to = layout.alias_dir().join("new.byk.json");
            symlink(temp.path().join("gone.byk.json"), &to).unwrap();

            let err = apply(&Scope::Alias, "ops", "new", &layout).unwrap_err();

            assert!(err.starts_with("Target already exists:"));
            assert!(from.exists());
            assert!(to.is_symlink());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn accepts_one_name() {
        assert_eq!(parse_args(&args(&["new"])).unwrap(), "new");
    }

    #[test]
    fn rejects_missing_and_extra_arguments() {
        assert_eq!(
            parse_args(&args(&[])).unwrap_err(),
            "rename takes exactly one argument"
        );
        assert_eq!(
            parse_args(&args(&["a", "b"])).unwrap_err(),
            "rename takes exactly one argument"
        );
    }

    #[test]
    fn rejects_invalid_filename() {
        assert!(parse_args(&args(&["a.b"])).is_err());
    }
}
