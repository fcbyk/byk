//! `path`：输出目标文件的绝对路径。

use crate::file::io::path::Target;
use crate::i18n::tr;
use crate::model::PathLayout;

pub(crate) fn run(
    target: &Target,
    args: &[String],
    _layout: &PathLayout,
) -> Result<String, String> {
    if !args.is_empty() {
        return Err(tr!("path takes no arguments", "path 不接受参数").to_string());
    }
    Ok(format!("{}\n", target.path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::scope::Scope;
    use std::path::PathBuf;

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            PathBuf::from("/home/me/.byk"),
            PathBuf::from("/home/me/.byk/alias"),
        )
    }

    #[test]
    fn alias_path() {
        let layout = layout();
        let expected = format!("{}\n", layout.alias_dir().join("ops.byk.json").display());
        assert_eq!(
            run(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                &[],
                &layout
            )
            .unwrap(),
            expected
        );
    }

    #[test]
    fn anonymous_path() {
        let layout = layout();
        let expected = format!("{}\n", layout.alias_dir().join(".byk.json").display());
        assert_eq!(
            run(&Target::for_scope(&layout, Scope::Alias, ""), &[], &layout).unwrap(),
            expected
        );
    }

    #[test]
    fn rejects_arguments() {
        assert_eq!(
            run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &["extra".to_string()],
                &layout()
            )
            .unwrap_err(),
            "path takes no arguments"
        );
    }
}
