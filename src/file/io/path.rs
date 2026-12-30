//! 文件目标定位：`Target` 可以来自别名基础目录的文件名主干（`ref.<name>` /
//! `alias.anon`），也可以来自任意别名文件路径（`alias.file`）。

use std::path::{Path, PathBuf};

use crate::model::PathLayout;

/// 目标文件名：`<stem>.byk.json`，空 stem 为 `.byk.json`。
pub(crate) fn target_path(base: &Path, stem: &str) -> PathBuf {
    if stem.is_empty() {
        base.join(".byk.json")
    } else {
        base.join(format!("{}.byk.json", stem))
    }
}

/// 一次文件操作的目标。
#[derive(Clone, Debug)]
pub(crate) struct Target {
    /// 确认提示用的文件名主干；匿名文件为空，`prompt` 显示 `.byk.json`。
    pub(crate) stem: String,
    pub(crate) path: PathBuf,
    /// 命令里引用目标的写法（不含 `byk`）：`ref.ops`、`alias.anon`、`alias.file ~/x.byk.json`。
    pub(crate) invocation: String,
}

impl Target {
    /// 按文件名主干定位别名基础目录里的目标；空 stem 为匿名文件。
    pub(crate) fn for_stem(layout: &PathLayout, stem: &str) -> Self {
        let path = target_path(&layout.alias_dir(), stem);
        let invocation = if stem.is_empty() {
            "alias.anon".to_string()
        } else {
            format!("ref.{stem}")
        };
        Self {
            stem: stem.to_string(),
            path,
            invocation,
        }
    }

    /// 按任意别名文件路径构造目标（`alias.file <path>`）。
    pub(crate) fn for_path(path: PathBuf) -> Self {
        let stem = confirm_stem(&path);
        let invocation = format!("alias.file {}", crate::utils::path::display_path(&path));
        Self {
            stem,
            path,
            invocation,
        }
    }

    /// 同一目录下的另一个文件名（`rename` 用）。
    pub(crate) fn with_stem(&self, stem: &str) -> Self {
        let base = self.path.parent().unwrap_or_else(|| Path::new(""));
        Self {
            stem: stem.to_string(),
            path: target_path(base, stem),
            invocation: self.invocation.clone(),
        }
    }
}

/// 交互确认要求的词：`.byk.json` 去掉后缀为空，其余文件取文件名主干。
fn confirm_stem(path: &Path) -> String {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return String::new();
    };
    match name.strip_suffix(".byk.json") {
        Some(stem) => stem.to_string(),
        None => name.to_string(),
    }
}

/// 目标不存在时的错误。
pub(crate) fn not_found_message(target: &Target) -> String {
    crate::i18n::trf!(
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
    fn base_target_resolves_inside_the_alias_base() {
        let layout = PathLayout::from_dirs(PathBuf::from("/root"), PathBuf::from("/root/alias"));
        let named = Target::for_stem(&layout, "ops");
        assert_eq!(named.path, PathBuf::from("/root/alias/ops.byk.json"));
        assert_eq!(named.invocation, "ref.ops");

        let anonymous = Target::for_stem(&layout, "");
        assert_eq!(anonymous.path, PathBuf::from("/root/alias/.byk.json"));
        assert_eq!(anonymous.invocation, "alias.anon");
    }

    #[test]
    fn path_target_keeps_the_path_and_file_stem() {
        let target = Target::for_path(PathBuf::from("/tmp/ops.byk.json"));
        assert_eq!(target.path, PathBuf::from("/tmp/ops.byk.json"));
        assert_eq!(target.stem, "ops");
        assert_eq!(target.invocation, "alias.file /tmp/ops.byk.json");

        let anonymous = Target::for_path(PathBuf::from("/tmp/.byk.json"));
        assert_eq!(anonymous.stem, "");
    }

    #[test]
    fn with_stem_stays_in_the_same_directory() {
        let layout = PathLayout::from_dirs(PathBuf::from("/root"), PathBuf::from("/root/alias"));
        let target = Target::for_stem(&layout, "ops").with_stem("new");
        assert_eq!(target.stem, "new");
        assert_eq!(target.path, PathBuf::from("/root/alias/new.byk.json"));
    }
}
