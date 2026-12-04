//! 统一别名查找：文件空间只在一个文件内下钻，合并空间沿全部来源下钻。

use super::exact::{LoadFailure, load_file_by_key};
use super::file_path::{FilePathTarget, resolve_file_path};
use super::merge::{
    MergedResolution, collect_merged_paths, load_merged, resolve_merged_group, resolve_merged_path,
};
use crate::model::PathLayout;
use crate::model::{MergedConfig, ResolvedAlias, build_file_key};

/// 命中的别名及其展示用 key 与未参与寻址的参数。
pub struct LookupMatch {
    pub resolved: ResolvedAlias,
    pub display_source: String,
    /// `work@file.key` 之后的参数，或合并空间叶子之后的剩余参数。
    pub remaining: Vec<String>,
}

/// 查找失败的原因。
#[derive(Debug)]
pub enum LookupFailure {
    FileNotFound {
        file_key: String,
    },
    /// 文件存在，但读取、解析或链接目标加载失败。
    FileUnavailable {
        file_key: String,
        reason: String,
    },
    /// `$` 开头的路径段是保留字段或给其他程序的自定义字段，永远不是别名。
    ReservedField {
        file_key: String,
        alias_key: String,
    },
    /// 命中的是文件作用域分组：不执行，交给终端列子别名。
    Group {
        path: String,
        children: MergedConfig,
    },
    /// 合并空间查找失败；`suggestions` 供终端提示使用。
    AliasNotFound {
        key: String,
        suggestions: Vec<String>,
    },
    /// 同一路径被多个文件定义；只列来源，交给调用方提示精确写法。
    AliasAmbiguous {
        path: String,
        sources: Vec<String>,
    },
    /// 文件内的查找失败：文案已经拼好，调用方原样打印。
    Message(String),
}

/// 查找别名：首个 token 是文件地址（`work@file` / `alias@file` / `work@`）时
/// 只在该文件内下钻，否则沿合并命名空间下钻。
///
/// 判定进文件空间后文件不存在就是错误，不回退到别名查找——否则用户永远不知道
/// 自己的 `work@bbb` 为什么没生效。
pub fn lookup(layout: &PathLayout, tokens: &[String]) -> Result<LookupMatch, LookupFailure> {
    let first = tokens.first().map(String::as_str).unwrap_or("");

    if let Some(file_key) = file_address(layout, first) {
        return lookup_in_file(layout, &file_key, &tokens[1..]);
    }

    let merged = load_merged(layout);
    match resolve_merged_path(&merged, tokens) {
        MergedResolution::Hit(hit) => {
            let display_source = if hit.consumed.is_empty() {
                hit.resolved.source.clone()
            } else {
                format!("{} {}", hit.resolved.source, hit.consumed.join(" "))
            };
            Ok(LookupMatch {
                resolved: hit.resolved.clone(),
                display_source,
                remaining: hit.remaining,
            })
        }
        MergedResolution::Conflict { path, sources } => {
            Err(LookupFailure::AliasAmbiguous { path, sources })
        }
        MergedResolution::NotFound => Err(LookupFailure::AliasNotFound {
            key: tokens.join(" "),
            suggestions: suggestions(&merged, tokens),
        }),
    }
}

/// token 是文件地址时返回它的文件 key。
///
/// 点号不再是文件名的一部分：`work@ops.build` 里 `ops.build` 不是一个文件，
/// 它也就不是文件地址。
fn file_address(layout: &PathLayout, token: &str) -> Option<String> {
    let (scope, stem) = layout.domains().parse(token)?;
    if stem.contains('.') {
        return None;
    }
    Some(build_file_key(stem, &scope))
}

/// 文件空间的下钻：候选文件集只有一个，走的是合并空间同一套按段查找。
fn lookup_in_file(
    layout: &PathLayout,
    file_key: &str,
    tokens: &[String],
) -> Result<LookupMatch, LookupFailure> {
    let file = match load_file_by_key(layout, file_key) {
        Ok(file) => file,
        Err(LoadFailure::NotFound) => {
            return Err(LookupFailure::FileNotFound {
                file_key: file_key.to_string(),
            });
        }
        Err(LoadFailure::Failed(reason)) => {
            return Err(LookupFailure::FileUnavailable {
                file_key: file_key.to_string(),
                reason,
            });
        }
    };

    if let Some(part) = tokens.iter().find(|part| part.starts_with('$')) {
        return Err(LookupFailure::ReservedField {
            file_key: file_key.to_string(),
            alias_key: part.clone(),
        });
    }

    match resolve_file_path(&file, tokens) {
        Ok(FilePathTarget::Leaf {
            resolved,
            display_source,
            remaining,
        }) => Ok(LookupMatch {
            resolved,
            display_source,
            remaining,
        }),
        Ok(FilePathTarget::Group { path, children }) => {
            Err(LookupFailure::Group { path, children })
        }
        // 文件内的失败文案已经写全了「哪个文件的哪一段」，原样透出
        Err(message) => Err(LookupFailure::Message(message)),
    }
}

/// 直接执行分组时用于渲染子别名的素材。
pub struct GroupView {
    /// 消费掉的寻址路径（空格或点号连接），用于 `Usage` 头。
    pub path: String,
    /// 分组下的直接子节点表。
    pub children: MergedConfig,
}

/// 若 tokens 在合并空间命中纯分组，返回其子别名视图；否则返回 `None`。
pub fn lookup_group(layout: &PathLayout, tokens: &[String]) -> Option<GroupView> {
    let merged = load_merged(layout);
    let hit = resolve_merged_group(&merged, tokens)?;
    Some(GroupView {
        path: hit.consumed.join(" "),
        children: hit.node.children.clone(),
    })
}

/// 与输入同层级或互为父级的别名，最多 5 条（按空格路径展示）。
fn suggestions(merged: &MergedConfig, tokens: &[String]) -> Vec<String> {
    let key = tokens.join(" ");
    let descendants = format!("{} ", key);
    collect_merged_paths(merged, "")
        .into_iter()
        .filter(|item| item.starts_with(&descendants) || key.starts_with(&format!("{} ", item)))
        .take(5)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AliasValue, MergedNode};
    use crate::resolve::to_alias_definition;

    fn leaf() -> MergedNode {
        MergedNode {
            alias: Some(ResolvedAlias {
                definition: to_alias_definition(&AliasValue::Str("echo x".into())),
                source: "work@test".into(),
                source_path: None,
                paths: Vec::new(),
            }),
            ..Default::default()
        }
    }

    fn branch(children: &[(&str, MergedNode)]) -> MergedNode {
        MergedNode {
            children: children
                .iter()
                .map(|(key, node)| (key.to_string(), node.clone()))
                .collect(),
            ..Default::default()
        }
    }

    fn tokens(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn suggestions_include_children_and_parents() {
        let merged: MergedConfig = [(
            "deploy".to_string(),
            branch(&[("dev", leaf()), ("prod", leaf())]),
        )]
        .into_iter()
        .collect();

        let children = suggestions(&merged, &tokens(&["deploy"]));
        assert!(children.contains(&"deploy dev".to_string()));
        assert!(children.contains(&"deploy prod".to_string()));

        assert_eq!(
            suggestions(&merged, &tokens(&["deploy", "prod", "extra"])),
            vec!["deploy prod".to_string()]
        );
    }
}
