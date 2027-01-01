//! 合并树节点的展示摘要：帮助列表与补全共用同一份规则。

use std::path::{Path, PathBuf};

use crate::i18n::tr;
use crate::model::{Command, Description, MergedNode, ResolvedAlias};
use crate::utils::display;
use crate::utils::path::display_path;

/// 命令的展示与兼容文本：shell 原样返回，argv 按当前平台规则引用后拼接，
/// 顺序执行列出目标别名。
pub(crate) fn render_command(command: &Command) -> String {
    match command {
        Command::Shell(text) => text.clone(),
        Command::Exec(argv) => crate::utils::quote::join(argv),
        Command::Sequence(paths) => format!("-> {}", paths.join(", ")),
    }
}

/// 合并树节点的单行摘要：叶子给命令/描述，分组给描述或 `Alias group` + 直接子别名计数。
pub(crate) fn node_summary(node: &MergedNode) -> Option<String> {
    if node.conflicted {
        return Some(tr!("multiple sources", "多个来源").to_string());
    }
    if node.children.is_empty() {
        node.alias.as_ref().map(alias_display_text)
    } else {
        let text = node
            .description
            .as_ref()
            .and_then(Description::text)
            .map(str::to_string)
            .unwrap_or_else(|| tr!("Alias group", "别名分组").to_string());
        let suffix = if node.sources.len() > 1 {
            format!("#merge-{}", count_direct_aliases(node))
        } else {
            format!("#{}", count_direct_aliases(node))
        };
        Some(format!("{} {}", text, suffix))
    }
}

/// 统计分组下直接的子别名数量（只数直接子节点中的叶子，不含嵌套分组）。
pub(crate) fn count_direct_aliases(node: &MergedNode) -> usize {
    node.children
        .values()
        .filter(|child| child.alias.is_some())
        .count()
}

/// 叶子别名的展示文本：有描述用描述，否则命令（cwd 相对路径附括号）。
pub(crate) fn alias_display_text(resolved: &ResolvedAlias) -> String {
    let definition = &resolved.definition;
    // cwd 相对路径以别名来源文件所在目录为基准解析，
    // 无 source_path 时回退到 ~/.fcbyk/alias/
    let base_dir = resolved.source_path.as_deref().and_then(|p| p.parent());
    // 有描述时描述就是用户挑好的一行摘要，cwd 属于实现细节；
    // 无描述时回退显示命令，此时路径才有辨识价值。
    if let Some(desc) = definition.description.as_ref().and_then(Description::text) {
        desc.to_string()
    } else {
        let command = display::escape_for_display(&render_command(&definition.command));
        match definition.cwd.as_ref() {
            Some(cwd) => format!("{} ({})", command, resolve_cwd_display(cwd, base_dir)),
            None => command,
        }
    }
}

/// 相对路径以 `base_dir` 为基准 resolve；不碰文件系统，路径不存在也能算。
/// 在 `$HOME` 下则替换为 `~` 前缀。
fn resolve_cwd_display(cwd: &str, base_dir: Option<&Path>) -> String {
    let cwd_path = Path::new(cwd);
    let resolved = if cwd_path.is_absolute() {
        cwd_path.to_path_buf()
    } else if let Some(base) = base_dir {
        normalize(&base.join(cwd_path))
    } else {
        normalize(cwd_path)
    };
    display_path(&resolved)
}

/// 消除 `.` 和 `..` 组件，不依赖文件系统。
fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => { /* skip "." */ }
            std::path::Component::ParentDir => {
                result.pop();
            }
            other => result.push(other),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_cwd_absolute_path() {
        let result = resolve_cwd_display("/usr/local/bin", None);
        assert_eq!(result, "/usr/local/bin");
    }

    #[test]
    fn resolve_cwd_relative_with_base() {
        let base = Path::new("/home/user/project");
        let result = resolve_cwd_display("./src", Some(base));
        assert_eq!(result, "/home/user/project/src");
    }

    #[test]
    fn resolve_cwd_relative_without_base() {
        let result = resolve_cwd_display("./foo", None);
        assert_eq!(result, "foo");
    }

    #[test]
    fn resolve_cwd_with_parent_dir() {
        let base = Path::new("/home/user/project/src");
        let result = resolve_cwd_display("../lib", Some(base));
        assert_eq!(result, "/home/user/project/lib");
    }

    #[test]
    fn normalize_simple_path() {
        let result = normalize(Path::new("foo/bar"));
        assert_eq!(result, PathBuf::from("foo/bar"));
    }

    #[test]
    fn normalize_removes_current_dir() {
        let result = normalize(Path::new("./foo/./bar"));
        assert_eq!(result, PathBuf::from("foo/bar"));
    }

    #[test]
    fn normalize_resolves_parent_dir() {
        let result = normalize(Path::new("foo/bar/../baz"));
        assert_eq!(result, PathBuf::from("foo/baz"));
    }

    #[test]
    fn normalize_multiple_parent_dirs() {
        let result = normalize(Path::new("a/b/c/../../d"));
        assert_eq!(result, PathBuf::from("a/d"));
    }

    #[test]
    fn normalize_parent_beyond_root() {
        let result = normalize(Path::new("foo/../../.."));
        assert_eq!(result.as_os_str(), "");
    }
}
