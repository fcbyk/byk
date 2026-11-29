//! `path`：输出目标文件的绝对路径。

use crate::filecmd::io::path::resolve_target;
use crate::model::{PathLayout, Scope};

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<String, String> {
    if !args.is_empty() {
        return Err("path takes no arguments".to_string());
    }
    let path = resolve_target(scope, stem, layout)?;
    Ok(format!("{}\n", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            PathBuf::from("/home/me/.byk"),
            PathBuf::from("/home/me/.byk/alias"),
        )
    }

    fn global() -> Scope {
        Scope::Named("global".into())
    }

    #[test]
    fn global_path() {
        let layout = layout();
        let expected = format!("{}\n", layout.alias_dir().join("ops.byk.json").display());
        assert_eq!(run(&global(), "ops", &[], &layout).unwrap(), expected);
    }

    #[test]
    fn anonymous_path() {
        let layout = layout();
        let expected = format!("{}\n", layout.alias_dir().join(".byk.json").display());
        assert_eq!(run(&global(), "", &[], &layout).unwrap(), expected);
    }

    #[test]
    fn rejects_arguments() {
        assert_eq!(
            run(&global(), "ops", &["extra".to_string()], &layout()).unwrap_err(),
            "path takes no arguments"
        );
    }
}
