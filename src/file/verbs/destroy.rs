//! `destroy` 的入口参数解析。

use crate::file::io::path::Target;
use crate::i18n::tr;
use crate::model::PathLayout;

pub(crate) use imp::Outcome;

pub(crate) fn run(
    target: &Target,
    args: &[String],
    layout: &PathLayout,
) -> Result<Outcome, String> {
    imp::apply(target, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<bool, String> {
    match args {
        [] => Ok(false),
        [flag] if flag == "--yes" => Ok(true),
        _ => Err(tr!("destroy accepts only --yes", "destroy 只接受 --yes").to_string()),
    }
}

mod imp {
    //! `destroy`：删除别名文件。

    use crate::i18n::{tr, trf};
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use crate::file::io::path::{Target, not_found_message};
    use crate::file::io::summary;
    use crate::file::io::summary::ContentSummary;
    use crate::model::PathLayout;
    use crate::prompt;
    use crate::prompt::Confirmation;

    #[derive(Debug)]
    pub(crate) enum Outcome {
        Removed { path: PathBuf, symlink: bool },
        Cancelled,
        Mismatch,
    }

    pub(crate) fn apply(
        target: &Target,
        yes: bool,
        layout: &PathLayout,
    ) -> Result<Outcome, String> {
        let path = target.path.clone();

        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(not_found_message(target, layout, "destroy"));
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

        if metadata.file_type().is_dir() {
            return Err(trf!(
                "Refusing to remove directory: {}",
                "拒绝删除目录：{}",
                path.display()
            ));
        }

        let symlink = metadata.file_type().is_symlink();

        if !yes {
            prompt::require_tty(&path, "remove")?;

            let (title, note) = if symlink {
                (
                    tr!("This will remove the symlink:", "这将移除符号链接："),
                    tr!(
                        "(the link target will not be touched)",
                        "（不会改动链接目标）"
                    )
                    .to_string(),
                )
            } else {
                let note = match summary::summarize(&path) {
                    ContentSummary::Empty => summary::aliases_label(0),
                    ContentSummary::Aliases(count) => summary::aliases_label(count),
                    ContentSummary::Link => tr!(
                        "(link file; aliases are stored in its target)",
                        "（链接文件；别名存放在其目标中）"
                    )
                    .to_string(),
                    ContentSummary::Unreadable => {
                        tr!("(alias count unavailable)", "（无法统计别名数量）").to_string()
                    }
                };
                (tr!("This will permanently remove:", "这将永久删除："), note)
            };
            match prompt::confirm(&path, &target.stem, title, Some(&note))? {
                Confirmation::Confirmed => {}
                Confirmation::Cancelled => return Ok(Outcome::Cancelled),
                Confirmation::Mismatch => return Ok(Outcome::Mismatch),
            }
        }

        fs::remove_file(&path).map_err(|e| {
            trf!(
                "Failed to remove {}: {}",
                "删除 {} 失败：{}",
                path.display(),
                e
            )
        })?;

        Ok(Outcome::Removed { path, symlink })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::file::scope::Scope;

        fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
            PathLayout::from_dirs(
                temp.path().to_path_buf(),
                temp.path().join(".byk").join("alias"),
            )
        }

        #[test]
        fn run_with_yes_removes_file() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join("ops.byk.json");
            fs::write(&path, "{}").unwrap();

            let outcome = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap();

            assert!(matches!(outcome, Outcome::Removed { symlink: false, .. }));
            assert!(!path.exists());
        }

        #[test]
        fn run_missing_file_is_an_error() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("File not found:"));
        }

        #[test]
        fn run_refuses_directory() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = layout.alias_dir().join("ops.byk.json");
            fs::create_dir_all(&path).unwrap();

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap_err();

            assert!(err.contains("Refusing to remove directory"));
            assert!(path.is_dir());
        }

        #[cfg(unix)]
        #[test]
        fn run_removes_symlink_only() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            fs::write(&real, "{}").unwrap();
            let link = layout.alias_dir().join("ops.byk.json");
            symlink(&real, &link).unwrap();

            let outcome = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap();

            assert!(matches!(outcome, Outcome::Removed { symlink: true, .. }));
            assert!(fs::symlink_metadata(&link).is_err());
            assert!(real.exists());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes() -> Vec<String> {
        vec!["--yes".to_string()]
    }

    #[test]
    fn default_is_interactive() {
        assert_eq!(parse_args(&[]), Ok(false));
    }

    #[test]
    fn accepts_yes() {
        assert_eq!(parse_args(&yes()), Ok(true));
    }

    #[test]
    fn rejects_other_arguments() {
        assert!(parse_args(&["--force".to_string()]).is_err());
        assert!(parse_args(&["--yes".to_string(), "extra".to_string()]).is_err());
    }
}
