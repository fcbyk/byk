//! 文件目标定位：`Target` 始终指向别名基础目录里的一个别名文件。

use std::path::{Path, PathBuf};

use crate::i18n::trf;
use crate::model::PathLayout;

/// 目标文件名：`<stem>.byk.json`，空 stem 为 `.byk.json`。
pub(crate) fn target_path(base: &Path, stem: &str) -> PathBuf {
    if stem.is_empty() {
        base.join(".byk.json")
    } else {
        base.join(format!("{}.byk.json", stem))
    }
}

/// 一次文件命令的目标：别名基础目录里的一个别名文件。
#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) stem: String,
    pub(crate) path: PathBuf,
}

impl Target {
    /// 按文件名主干定位别名基础目录里的目标；空 stem 为匿名文件。
    pub(crate) fn for_stem(layout: &PathLayout, stem: &str) -> Self {
        let path = target_path(&layout.alias_dir(), stem);
        Self {
            stem: stem.to_string(),
            path,
        }
    }

    /// 同一目录下的另一个文件名（`rename` 用）。
    pub(crate) fn with_stem(&self, stem: &str) -> Self {
        let base = self.path.parent().unwrap_or_else(|| Path::new(""));
        Self {
            stem: stem.to_string(),
            path: target_path(base, stem),
        }
    }

    /// 命令行与提示里的目标写法：匿名文件显示为 `.`。
    pub(crate) fn display_name(&self) -> String {
        if self.stem.is_empty() {
            ".".to_string()
        } else {
            self.stem.clone()
        }
    }
}

/// 目标不存在时的错误。
pub(crate) fn not_found_message(target: &Target) -> String {
    trf!(
        "File not found: {}",
        "文件不存在：{}",
        target.path.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_path_named_and_anonymous() {
        assert_eq!(
            target_path(Path::new("/base"), "ops"),
            PathBuf::from("/base/ops.byk.json")
        );
        assert_eq!(
            target_path(Path::new("/base"), ""),
            PathBuf::from("/base/.byk.json")
        );
    }

    #[test]
    fn target_resolves_inside_the_alias_base() {
        let layout = PathLayout::from_dirs(PathBuf::from("/root"), PathBuf::from("/root/alias"));
        let named = Target::for_stem(&layout, "ops");
        assert_eq!(named.path, PathBuf::from("/root/alias/ops.byk.json"));
        assert_eq!(named.display_name(), "ops");

        let anonymous = Target::for_stem(&layout, "");
        assert_eq!(anonymous.path, PathBuf::from("/root/alias/.byk.json"));
        assert_eq!(anonymous.display_name(), ".");
    }

    #[test]
    fn with_stem_stays_in_the_same_directory() {
        let layout = PathLayout::from_dirs(PathBuf::from("/root"), PathBuf::from("/root/alias"));
        let target = Target::for_stem(&layout, "ops").with_stem("new");
        assert_eq!(target.stem, "new");
        assert_eq!(target.path, PathBuf::from("/root/alias/new.byk.json"));
    }
}
