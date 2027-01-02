//! `destroy` 的入口参数解析。

use crate::i18n::tr;
use crate::model::PathLayout;
use crate::model::Scope;

pub(crate) use imp::Outcome;

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<Outcome, String> {
    imp::apply(scope, stem, parse_args(args)?, layout)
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
    use std::path::{Path, PathBuf};

    use crate::file::io::path::{not_found_message, resolve_target};
    use crate::file::io::summary;
    use crate::file::io::summary::ContentSummary;
    use crate::file::prompt;
    use crate::file::prompt::Confirmation;
    use crate::model::PathLayout;
    use crate::model::Scope;
    use crate::resolve::deps_dir;

    #[derive(Debug)]
    pub(crate) enum Outcome {
        Removed {
            path: PathBuf,
            symlink: bool,
            /// 一并删除的依赖目录；链接文件与符号链接没有（依赖属于目标）。
            deps: Option<PathBuf>,
        },
        Cancelled,
        Mismatch,
    }

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        yes: bool,
        layout: &PathLayout,
    ) -> Result<Outcome, String> {
        let target = resolve_target(scope, stem, layout)?;

        let metadata = match fs::symlink_metadata(&target) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(not_found_message(scope, stem, &target, layout, "destroy"));
            }
            Err(e) => {
                return Err(trf!(
                    "Failed to inspect {}: {}",
                    "检查 {} 失败：{}",
                    target.display(),
                    e
                ));
            }
        };

        if metadata.file_type().is_dir() {
            return Err(trf!(
                "Refusing to remove directory: {}",
                "拒绝删除目录：{}",
                target.display()
            ));
        }

        let symlink = metadata.file_type().is_symlink();

        // 链接文件（符号链接或 JSON 链接）的依赖属于目标，不在这里处理。
        let link = matches!(summary::summarize(&target), ContentSummary::Link);
        let deps = if symlink || link {
            None
        } else {
            deps_dir(&target).filter(|path| fs::symlink_metadata(path).is_ok())
        };

        if !yes {
            prompt::require_tty(&target, "remove")?;

            let (title, targets) = if symlink {
                (
                    tr!("This will remove the symlink:", "这将移除符号链接："),
                    vec![(
                        target.as_path(),
                        Some(
                            tr!(
                                "(the link target will not be touched)",
                                "（不会改动链接目标）"
                            )
                            .to_string(),
                        ),
                    )],
                )
            } else {
                let note = match summary::summarize(&target) {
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
                let mut targets: Vec<(&Path, Option<String>)> =
                    vec![(target.as_path(), Some(note))];
                if let Some(deps) = &deps {
                    targets.push((
                        deps.as_path(),
                        Some(tr!("(dependency directory)", "（依赖目录）").to_string()),
                    ));
                }
                (
                    tr!("This will permanently remove:", "这将永久删除："),
                    targets,
                )
            };
            match prompt::confirm_targets(&targets, stem, title)? {
                Confirmation::Confirmed => {}
                Confirmation::Cancelled => return Ok(Outcome::Cancelled),
                Confirmation::Mismatch => return Ok(Outcome::Mismatch),
            }
        }

        fs::remove_file(&target).map_err(|e| {
            trf!(
                "Failed to remove {}: {}",
                "删除 {} 失败：{}",
                target.display(),
                e
            )
        })?;

        if let Some(deps) = &deps {
            let result = match fs::symlink_metadata(deps) {
                Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(deps),
                _ => fs::remove_file(deps),
            };
            result.map_err(|e| {
                trf!(
                    "Failed to remove {}: {}",
                    "删除 {} 失败：{}",
                    deps.display(),
                    e
                )
            })?;
        }

        Ok(Outcome::Removed {
            path: target,
            symlink,
            deps,
        })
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

        #[test]
        fn run_with_yes_removes_file() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join("ops.byk.json");
            fs::write(&path, "{}").unwrap();

            let outcome = apply(&Scope::Alias, "ops", true, &layout).unwrap();

            assert!(matches!(outcome, Outcome::Removed { symlink: false, .. }));
            assert!(!path.exists());
        }

        #[test]
        fn run_with_yes_removes_the_deps_directory_too() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join("ops.byk.json");
            fs::write(&path, "{}").unwrap();
            let deps = layout.alias_dir().join(".byk_deps").join("ops");
            fs::create_dir_all(&deps).unwrap();

            let outcome = apply(&Scope::Alias, "ops", true, &layout).unwrap();

            let Outcome::Removed { deps: removed, .. } = outcome else {
                panic!("expected Removed, got {outcome:?}");
            };
            assert_eq!(removed.as_deref(), Some(deps.as_path()));
            assert!(!path.exists());
            assert!(!deps.exists());
        }

        #[test]
        fn run_without_a_deps_directory_reports_none() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join("ops.byk.json");
            fs::write(&path, "{}").unwrap();

            let outcome = apply(&Scope::Alias, "ops", true, &layout).unwrap();

            assert!(matches!(outcome, Outcome::Removed { deps: None, .. }));
        }

        #[test]
        fn run_missing_file_is_an_error() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);

            let err = apply(&Scope::Alias, "ops", true, &layout).unwrap_err();

            assert!(err.starts_with("File not found:"));
        }

        #[test]
        fn run_refuses_directory() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = layout.alias_dir().join("ops.byk.json");
            fs::create_dir_all(&path).unwrap();

            let err = apply(&Scope::Alias, "ops", true, &layout).unwrap_err();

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

            let outcome = apply(&Scope::Alias, "ops", true, &layout).unwrap();

            assert!(matches!(
                outcome,
                Outcome::Removed {
                    symlink: true,
                    deps: None,
                    ..
                }
            ));
            assert!(fs::symlink_metadata(&link).is_err());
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
            let deps = layout.alias_dir().join(".byk_deps").join("ops");
            fs::create_dir_all(&deps).unwrap();

            let outcome = apply(&Scope::Alias, "ops", true, &layout).unwrap();

            assert!(matches!(outcome, Outcome::Removed { deps: None, .. }));
            assert!(deps.exists());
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
