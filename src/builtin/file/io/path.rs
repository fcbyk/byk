//! 文件地址的解析与目标文件定位。

use std::fs;
use std::path::{Path, PathBuf};

use crate::i18n::trf;
use crate::model::{PathLayout, Scope};

/// 目标文件名：`<stem>.byk.json`，空 stem 为 `.byk.json`。
pub(crate) fn target_path(base: &Path, stem: &str) -> PathBuf {
    if stem.is_empty() {
        base.join(".byk.json")
    } else {
        base.join(format!("{}.byk.json", stem))
    }
}

/// 按域解析目标路径；`work` 取当前目录，命名域查注册表。
pub(crate) fn resolve_target(
    scope: &Scope,
    stem: &str,
    layout: &PathLayout,
) -> Result<PathBuf, String> {
    let root = layout
        .root_of(scope)
        .ok_or_else(|| trf!("Unknown domain: {}", "未知域：{}", scope.name()))?;
    Ok(target_path(&root, stem))
}

/// 目标不存在时的错误；别的域有同名文件时给出切换提示。
pub(crate) fn not_found_message(
    scope: &Scope,
    stem: &str,
    target: &Path,
    layout: &PathLayout,
    verb: &str,
) -> String {
    let mut message = trf!("File not found: {}", "文件不存在：{}", target.display());

    for other in std::iter::once(Scope::Work).chain(
        layout
            .domains()
            .names()
            .map(|name| Scope::Named(name.to_string())),
    ) {
        if &other == scope {
            continue;
        }
        let Ok(other_path) = resolve_target(&other, stem, layout) else {
            continue;
        };
        if other_path == target || fs::symlink_metadata(&other_path).is_err() {
            continue;
        }
        message.push_str(&trf!(
            "\nHint: another {} file exists at {}; use `byk {}{}.{}`",
            "\n提示：另一个 {} 文件存在于 {}；请用 `byk {}{}.{}`",
            other.name(),
            other_path.display(),
            other.token(),
            stem,
            verb
        ));
        break;
    }

    message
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
}
