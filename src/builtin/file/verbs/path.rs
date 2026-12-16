//! `path`：输出目标文件的绝对路径。

use crate::builtin::file::io::path::resolve_target;
use crate::i18n::tr;
use crate::model::{PathLayout, Scope};

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<String, String> {
    if !args.is_empty() {
        return Err(tr!("path takes no arguments", "path 不接受参数").to_string());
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

    fn alias() -> Scope {
        Scope::Named("alias".into())
    }

    #[test]
    fn alias_path() {
        let layout = layout();
        let expected = format!("{}\n", layout.alias_dir().join("ops.byk.json").display());
        assert_eq!(run(&alias(), "ops", &[], &layout).unwrap(), expected);
    }

    #[test]
    fn anonymous_path() {
        let layout = layout();
        let expected = format!("{}\n", layout.alias_dir().join(".byk.json").display());
        assert_eq!(run(&alias(), "", &[], &layout).unwrap(), expected);
    }

    #[test]
    fn rejects_arguments() {
        assert_eq!(
            run(&alias(), "ops", &["extra".to_string()], &layout()).unwrap_err(),
            "path takes no arguments"
        );
    }
}
