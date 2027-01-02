//! 合并树与原始别名值的展示摘要：帮助、仪表盘与补全共用同一份规则。
//!
//! 摘要由正文和可选的行尾标签组成：`#exec` / `#seq` 标命令形态，`#N` /
//! `#merge-N` 是分组计数，`#clash` 标冲突。`--desc` 只替换正文，标签照常追加。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::i18n::tr;
use crate::model::{Command, Description, MergedNode, ResolvedAlias};
use crate::utils::display;
use crate::utils::path::display_path;

use super::{
    apply_inherited, is_alias_value, is_metadata_key, to_alias_definition, to_alias_value,
};

/// 一条展示摘要：正文与行尾标签分开，供不同输出层自行着色。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) text: String,
    pub(crate) tag: Option<String>,
    /// 标签是否为冲突专用的 `#clash`（渲染成黄色警告）。
    pub(crate) clash: bool,
}

impl Summary {
    /// 拼成单行文本：`正文 #标签`（无标签时只有正文）。
    pub(crate) fn line(&self) -> String {
        match &self.tag {
            Some(tag) => format!("{} {}", self.text, tag),
            None => self.text.clone(),
        }
    }
}

/// 命令正文：壳字符串原样返回，argv 按当前平台规则引用后拼接，顺序别名
/// 列出目标别名。
pub(crate) fn render_command(command: &Command) -> String {
    match command {
        Command::Shell(text) => text.clone(),
        Command::Exec(argv) => crate::utils::quote::join(argv),
        Command::Sequence(paths) => paths.join(", "),
    }
}

/// 命令形态对应的行尾标签；壳字符串不加标签。
fn command_tag(command: &Command) -> Option<&'static str> {
    match command {
        Command::Shell(_) => None,
        Command::Exec(_) => Some("#exec"),
        Command::Sequence(_) => Some("#seq"),
    }
}

/// 合并树节点的摘要：冲突给 `#clash`，叶子给命令/描述，分组给描述或
/// `Alias group` + 直接子别名计数。
pub(crate) fn node_summary_parts(node: &MergedNode) -> Option<Summary> {
    if node.conflicted {
        return Some(Summary {
            text: tr!("multiple sources", "多个来源").to_string(),
            tag: Some("#clash".to_string()),
            clash: true,
        });
    }
    if node.children.is_empty() {
        return node.alias.as_ref().map(alias_summary);
    }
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
    Some(Summary {
        text,
        tag: Some(suffix),
        clash: false,
    })
}

/// 合并树节点的单行摘要文本（补全等只要纯文本的调用方用）。
pub(crate) fn node_summary(node: &MergedNode) -> Option<String> {
    node_summary_parts(node).map(|summary| summary.line())
}

/// 统计分组下直接的子别名数量（只数直接子节点中的叶子，不含嵌套分组）。
pub(crate) fn count_direct_aliases(node: &MergedNode) -> usize {
    node.children
        .values()
        .filter(|child| child.alias.is_some())
        .count()
}

/// 叶子别名的摘要：`--desc` 或命令/描述，命令形态标签独立追加。
///
/// 有描述时描述就是用户挑好的一行摘要，cwd 属于实现细节；无描述时回退显示
/// 命令，此时 cwd 相对别名来源文件所在目录解析（无 source_path 时回退到
/// `~/.fcbyk/alias/`）。
pub(crate) fn alias_summary(resolved: &ResolvedAlias) -> Summary {
    let definition = &resolved.definition;
    let base_dir = resolved.source_path.as_deref().and_then(|p| p.parent());
    let text = if let Some(desc) = definition.description.as_ref().and_then(Description::text) {
        desc.to_string()
    } else {
        let command = display::escape_for_display(&render_command(&definition.command));
        match definition.cwd.as_ref() {
            Some(cwd) => format!("{} ({})", command, resolve_cwd_display(cwd, base_dir)),
            None => command,
        }
    };
    Summary {
        text,
        tag: command_tag(&definition.command).map(str::to_string),
        clash: false,
    }
}

/// 原始别名值的摘要：规则与合并树一致（`--desc` 与标签共存）。
///
/// `inherited_cwd` 是所在分组生效的 `--cwd`，`source_path` 是别名文件路径，
/// 用来把相对 cwd 解析成展示路径。
pub(crate) fn value_summary(
    value: &Value,
    inherited_cwd: Option<&str>,
    source_path: Option<&Path>,
) -> Option<Summary> {
    if let Some(object) = value.as_object() {
        let has_children = object.keys().any(|key| !is_metadata_key(key));
        if has_children || !is_alias_value(value) {
            return Some(group_value_summary(object));
        }
    }

    let value = to_alias_value(value)?;
    let value = apply_inherited(value, inherited_cwd, None);
    let definition = to_alias_definition(&value);
    let resolved = ResolvedAlias {
        definition,
        source: String::new(),
        source_path: source_path.map(Path::to_path_buf),
        paths: Vec::new(),
        untrusted: false,
    };
    Some(alias_summary(&resolved))
}

/// 原始 JSON 分组的摘要：`--desc` 或 `Alias group`，计数只数直接子别名。
fn group_value_summary(object: &Map<String, Value>) -> Summary {
    let text = object
        .get("--desc")
        .and_then(Description::from_json)
        .and_then(|description| description.text().map(str::to_string))
        .unwrap_or_else(|| tr!("Alias group", "别名分组").to_string());
    let count = object
        .iter()
        .filter(|(key, child)| !is_metadata_key(key) && is_alias_value(child))
        .count();
    Summary {
        text,
        tag: Some(format!("#{count}")),
        clash: false,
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
    use crate::model::{AliasValue, Mode};
    use serde_json::json;

    fn resolved_from_value(value: &AliasValue) -> ResolvedAlias {
        ResolvedAlias {
            definition: to_alias_definition(value),
            source: "work@test".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        }
    }

    fn summary_of(value: &AliasValue) -> Summary {
        alias_summary(&resolved_from_value(value))
    }

    #[test]
    fn shell_string_has_no_tag() {
        let summary = summary_of(&AliasValue::Str("cargo fmt --all".into()));
        assert_eq!(summary.text, "cargo fmt --all");
        assert_eq!(summary.tag, None);
        assert_eq!(summary.line(), "cargo fmt --all");
    }

    #[test]
    fn exec_array_shows_quoted_argv_and_exec_tag() {
        let argv: Vec<String> = vec!["git".into(), "commit".into(), "-m".into(), "fix bug".into()];
        let summary = summary_of(&AliasValue::Exec(argv.clone()));
        // 引号规则随平台（POSIX 单引号 / Windows 双引号），预期值按当前平台拼接
        let joined = crate::utils::quote::join(&argv);
        assert_eq!(summary.text, joined);
        assert_eq!(summary.tag.as_deref(), Some("#exec"));
        assert_eq!(summary.line(), format!("{joined} #exec"));
    }

    #[test]
    fn sequence_array_lists_paths_and_seq_tag() {
        let summary = summary_of(&AliasValue::Sequence(vec![
            "dev.lint".into(),
            "dev.test".into(),
        ]));
        assert_eq!(summary.text, "dev.lint, dev.test");
        assert_eq!(summary.tag.as_deref(), Some("#seq"));
        assert_eq!(summary.line(), "dev.lint, dev.test #seq");
    }

    #[test]
    fn description_coexists_with_command_tag() {
        let summary = summary_of(&AliasValue::Meta {
            cmd: Command::Sequence(vec!["a".into(), "b".into()]),
            cwd: None,
            mode: Some(Mode::Normal),
            description: Some(Description::Plain("一键检查".into())),
        });
        assert_eq!(summary.line(), "一键检查 #seq");
    }

    #[test]
    fn conflicted_node_shows_clash_tag() {
        let mut node = MergedNode {
            alias: Some(resolved_from_value(&AliasValue::Str("echo hi".into()))),
            ..Default::default()
        };
        node.conflicted = true;
        let summary = node_summary_parts(&node).unwrap();
        assert!(summary.clash);
        assert_eq!(summary.line(), "multiple sources #clash");
    }

    #[test]
    fn raw_value_summary_matches_model_summary() {
        let value = json!({"x": "echo x"});
        let summary = value_summary(&value, None, None).unwrap();
        assert_eq!(summary.line(), "Alias group #1");

        let value = json!({"--cmd": [1, "bash", "-c", "a b"], "--desc": "跑脚本"});
        let summary = value_summary(&value, None, None).unwrap();
        assert_eq!(summary.line(), "跑脚本 #exec");

        let value = json!([1, "bash", "-c", "setup.sh"]);
        let summary = value_summary(&value, None, None).unwrap();
        assert_eq!(summary.line(), "bash -c setup.sh #exec");

        let value = json!([2, "dev.lint", "dev.test"]);
        let summary = value_summary(&value, None, None).unwrap();
        assert_eq!(summary.line(), "dev.lint, dev.test #seq");
    }

    #[test]
    fn raw_value_summary_inherits_group_cwd() {
        let value = json!("pwd");
        let summary = value_summary(&value, Some("/opt/app"), None).unwrap();
        assert_eq!(summary.line(), "pwd (/opt/app)");
    }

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
