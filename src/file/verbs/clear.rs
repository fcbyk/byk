//! `clear` 的入口参数解析。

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
        _ => Err(tr!("clear accepts only --yes", "clear 只接受 --yes").to_string()),
    }
}

mod imp {
    //! `clear`：把当前文件重置为空对象。

    use crate::i18n::{tr, trf};
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use crate::file::io::create::EMPTY_ALIAS_FILE;
    use crate::file::io::path::{Target, not_found_message};
    use crate::file::io::summary;
    use crate::file::io::summary::ContentSummary;
    use crate::model::PathLayout;
    use crate::prompt;
    use crate::prompt::Confirmation;

    #[derive(Debug)]
    pub(crate) enum Outcome {
        Cleared(PathBuf),
        AlreadyEmpty(PathBuf),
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
                return Err(not_found_message(target, layout, "clear"));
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
                "Refusing to clear symlink: {}\nHint: use destroy to remove the link",
                "拒绝清空符号链接：{}\n提示：用 destroy 移除该链接",
                path.display()
            ));
        }
        if metadata.file_type().is_dir() {
            return Err(trf!(
                "Refusing to clear directory: {}",
                "拒绝清空目录：{}",
                path.display()
            ));
        }

        let content = summary::summarize(&path);
        if content == ContentSummary::Empty {
            return Ok(Outcome::AlreadyEmpty(path));
        }

        if !yes {
            prompt::require_tty(&path, "clear")?;

            let note = match content {
                ContentSummary::Empty => unreachable!("handled above"),
                ContentSummary::Aliases(count) => summary::aliases_label(count),
                ContentSummary::Link => tr!(
                    "(link file; its target will not be touched)",
                    "（链接文件；不会改动其目标）"
                )
                .to_string(),
                ContentSummary::Unreadable => {
                    tr!("(content cannot be summarized)", "（无法汇总内容）").to_string()
                }
            };
            match prompt::confirm(
                &path,
                &target.stem,
                tr!("This will clear:", "这将清空："),
                Some(&note),
            )? {
                Confirmation::Confirmed => {}
                Confirmation::Cancelled => return Ok(Outcome::Cancelled),
                Confirmation::Mismatch => return Ok(Outcome::Mismatch),
            }
        }

        fs::write(&path, EMPTY_ALIAS_FILE).map_err(|e| {
            trf!(
                "Failed to clear {}: {}",
                "清空 {} 失败：{}",
                path.display(),
                e
            )
        })?;

        Ok(Outcome::Cleared(path))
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

        fn prepare(layout: &PathLayout, content: &str) -> PathBuf {
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let path = layout.alias_dir().join("ops.byk.json");
            fs::write(&path, content).unwrap();
            path
        }

        #[test]
        fn run_clears_object() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = prepare(&layout, r#"{"build": "echo build"}"#);

            let outcome = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap();

            assert!(matches!(outcome, Outcome::Cleared(cleared) if cleared == path));
            assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
        }

        #[test]
        fn run_clears_link_without_touching_target() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let target = temp.path().join("real.byk.json");
            fs::write(&target, "{\"hi\": \"echo hi\"}").unwrap();
            let link = serde_json::to_string(&target.to_string_lossy()).unwrap();
            let path = prepare(&layout, &link);

            let outcome = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap();

            assert!(matches!(outcome, Outcome::Cleared(cleared) if cleared == path));
            assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
            assert_eq!(
                fs::read_to_string(&target).unwrap(),
                "{\"hi\": \"echo hi\"}"
            );
        }

        #[test]
        fn run_already_empty_is_a_noop() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = prepare(&layout, "{}\n");

            let outcome = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap();

            assert!(matches!(outcome, Outcome::AlreadyEmpty(empty) if empty == path));
            assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
        }

        #[test]
        fn run_clears_invalid_json_with_yes() {
            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            let path = prepare(&layout, "{not json");

            let outcome = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap();

            assert!(matches!(outcome, Outcome::Cleared(cleared) if cleared == path));
            assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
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

            assert!(err.starts_with("Refusing to clear directory:"));
            assert!(path.is_dir());
        }

        #[cfg(unix)]
        #[test]
        fn run_refuses_symlink() {
            use std::os::unix::fs::symlink;

            let temp = tempfile::tempdir().unwrap();
            let layout = test_layout(&temp);
            fs::create_dir_all(layout.alias_dir()).unwrap();
            let real = temp.path().join("real.byk.json");
            fs::write(&real, "{\"hi\": \"echo hi\"}").unwrap();
            let link = layout.alias_dir().join("ops.byk.json");
            symlink(&real, &link).unwrap();

            let err = apply(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                true,
                &layout,
            )
            .unwrap_err();

            assert!(err.starts_with("Refusing to clear symlink:"));
            assert_eq!(fs::read_to_string(&real).unwrap(), "{\"hi\": \"echo hi\"}");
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
