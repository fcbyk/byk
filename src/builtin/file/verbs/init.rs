//! `init`：创建新的别名文件（空文件）。

use crate::i18n::tr;
use std::path::PathBuf;

use crate::builtin::file::io::create::{self as create, EMPTY_ALIAS_FILE};
use crate::model::{PathLayout, Scope};

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<PathBuf, String> {
    parse_args(args)?;

    let target = create::destination(scope, stem, layout)?;
    create::create(&target, EMPTY_ALIAS_FILE)?;
    Ok(target)
}

fn parse_args(args: &[String]) -> Result<(), String> {
    match args {
        [] => Ok(()),
        _ => Err(tr!("init takes no arguments", "init 不接收参数").to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(
            temp.path().to_path_buf(),
            temp.path().join(".byk").join("alias"),
        )
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn defaults_to_empty_file() {
        assert_eq!(parse_args(&[]), Ok(()));
    }

    #[test]
    fn rejects_other_arguments() {
        assert!(parse_args(&args(&["extra"])).is_err());
    }

    #[test]
    fn run_creates_dirs_and_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);

        let path = run(&Scope::Named("alias".into()), "ops", &[], &layout).unwrap();

        assert_eq!(path, layout.alias_dir().join("ops.byk.json"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
    }

    #[test]
    fn run_anonymous_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);

        let path = run(&Scope::Named("alias".into()), "", &[], &layout).unwrap();

        assert_eq!(path, layout.alias_dir().join(".byk.json"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
    }
}