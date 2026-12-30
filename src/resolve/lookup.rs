//! 统一别名查找：合并空间按空格下钻；文件作用域查找只在一个文件里下钻。

use std::path::Path;

use super::address::{ScopedLookup, resolve_file_at_path};
use super::merge::{
    MergedResolution, collect_merged_paths, load_merged, resolve_merged_group, resolve_merged_path,
};
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::model::{MergedConfig, ResolvedAlias};
use crate::utils::path::display_path;

/// 命中的别名及其展示用 key 与未参与寻址的参数。
pub struct LookupMatch {
    pub resolved: ResolvedAlias,
    /// 命中的别名路径，点连接（`dev.build`）；不含文件标签与参数。
    pub key: String,
    /// 叶子之后的剩余参数。
    pub remaining: Vec<String>,
}

/// 查找失败的原因。
#[derive(Debug)]
pub enum LookupFailure {
    FileNotFound {
        file_label: String,
    },
    /// 文件存在，但读取、解析或链接目标加载失败。
    FileUnavailable {
        file_label: String,
        reason: String,
    },
    /// 保留元数据字段不能作为路径段寻址。
    ReservedField {
        file_label: String,
        path: String,
    },
    /// 文件里没有这条别名；`suggestions` 已按命令行写法拼好。
    ScopedNotFound {
        file_label: String,
        path: String,
        suggestions: Vec<String>,
    },
    /// 命中的是分组：不执行，交给终端列子别名。
    Group {
        path: String,
        children: MergedConfig,
    },
    /// 合并空间查找失败；`suggestions` 供终端提示使用。
    AliasNotFound {
        key: String,
        suggestions: Vec<String>,
    },
    /// 同一路径被多个文件定义；只列来源，交给调用方提示作用域写法。
    AliasAmbiguous {
        path: String,
        sources: Vec<String>,
    },
}

impl LookupFailure {
    /// 终端与 `print resolve` 共用的文案。分组不在这里：它要渲染成子别名清单。
    pub fn message(&self) -> String {
        match self {
            LookupFailure::FileNotFound { file_label } => {
                trf!("Alias file not found: {}", "找不到别名文件：{}", file_label)
            }
            LookupFailure::FileUnavailable { file_label, reason } => trf!(
                "Alias file cannot be loaded: {}\n  {}\nRun `byk alias.check` for details.",
                "无法加载别名文件：{}\n  {}\n详情运行 `byk alias.check`。",
                file_label,
                reason
            ),
            LookupFailure::ReservedField { file_label, path } => trf!(
                "Not an alias (reserved metadata name): {} {}",
                "不是别名（保留元数据名称）：{} {}",
                file_label,
                path
            ),
            LookupFailure::ScopedNotFound {
                file_label,
                path,
                suggestions,
            } => with_suggestions(
                &trf!(
                    "Alias not found in {}: {}",
                    "在 {} 中找不到别名：{}",
                    file_label,
                    path
                ),
                suggestions,
            ),
            LookupFailure::AliasNotFound { key, suggestions } => with_suggestions(
                &trf!("Alias not found: {}", "找不到别名：{}", key),
                suggestions,
            ),
            LookupFailure::AliasAmbiguous { path, sources } => {
                let mut message = trf!(
                    "Alias {:?} exists in multiple files. Use a qualified form:",
                    "别名 {:?} 存在于多个文件中。请使用限定写法：",
                    path
                );
                let alias_path = path.split('.').collect::<Vec<_>>().join(" ");
                for source in sources {
                    let target = if source.is_empty() {
                        "alias.anon".to_string()
                    } else {
                        format!("ref.{source}")
                    };
                    message.push_str(&format!("\n  byk {target} {alias_path}"));
                }
                message
            }
            LookupFailure::Group { path, .. } => trf!(
                "Not an executable alias (group): {}",
                "不是可执行的别名（分组）：{}",
                path
            ),
        }
    }
}

fn with_suggestions(message: &str, suggestions: &[String]) -> String {
    if suggestions.is_empty() {
        message.to_string()
    } else {
        trf!(
            "{}\nDid you mean:\n  {}",
            "{}\n是否想输入：\n  {}",
            message,
            suggestions.join("\n  ")
        )
    }
}

/// 在合并空间里查找：空格逐词下钻，最长前缀匹配、遇叶子即停。
pub fn lookup(layout: &PathLayout, tokens: &[String]) -> Result<LookupMatch, LookupFailure> {
    let merged = load_merged(layout);
    match resolve_merged_path(&merged, tokens) {
        MergedResolution::Hit(hit) => {
            let key = hit.consumed.join(".");
            Ok(LookupMatch {
                resolved: hit.resolved.clone(),
                key,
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

/// 按实际路径在一个文件里查找；标签取文件路径，入口写法由调用方传入。
pub fn lookup_file_path(
    layout: &PathLayout,
    path: &Path,
    tokens: &[String],
    entry: &str,
) -> Result<LookupMatch, LookupFailure> {
    lookup_scoped(
        resolve_file_at_path(layout, path, tokens, entry),
        &display_path(path),
    )
}

fn lookup_scoped(result: ScopedLookup, file_label: &str) -> Result<LookupMatch, LookupFailure> {
    match result {
        ScopedLookup::Found {
            resolved,
            key,
            remaining,
        } => Ok(LookupMatch {
            resolved,
            key,
            remaining,
        }),
        ScopedLookup::Group { path, children } => Err(LookupFailure::Group { path, children }),
        ScopedLookup::FileNotFound => Err(LookupFailure::FileNotFound {
            file_label: file_label.to_string(),
        }),
        ScopedLookup::FileUnavailable { reason } => Err(LookupFailure::FileUnavailable {
            file_label: file_label.to_string(),
            reason,
        }),
        ScopedLookup::NotFound { path, suggestions } => Err(LookupFailure::ScopedNotFound {
            file_label: file_label.to_string(),
            path,
            suggestions,
        }),
        ScopedLookup::Reserved { path } => Err(LookupFailure::ReservedField {
            file_label: file_label.to_string(),
            path,
        }),
    }
}

/// 直接执行分组时用于渲染子别名的素材。
pub struct GroupView {
    /// 消费掉的寻址路径（空格连接），用于 `Usage` 头。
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

    #[test]
    fn scoped_miss_names_the_file_and_the_path() {
        let failure = LookupFailure::ScopedNotFound {
            file_label: "~/ops.byk.json".into(),
            path: "deploy prd".into(),
            suggestions: vec!["~/ops.byk.json deploy prod".into()],
        };
        assert_eq!(
            failure.message(),
            "Alias not found in ~/ops.byk.json: deploy prd\nDid you mean:\n  ~/ops.byk.json deploy prod"
        );
    }

    #[test]
    fn ambiguity_points_at_ref_forms() {
        let failure = LookupFailure::AliasAmbiguous {
            path: "deploy".into(),
            sources: vec!["work".into(), "run".into()],
        };
        let message = failure.message();
        assert!(message.contains("byk ref.run deploy"), "{message}");
        assert!(message.contains("byk ref.work deploy"), "{message}");

        let anonymous = LookupFailure::AliasAmbiguous {
            path: "dev.build".into(),
            sources: vec![String::new(), "run".into()],
        };
        let message = anonymous.message();
        assert!(message.contains("byk alias.anon dev build"), "{message}");
        assert!(message.contains("byk ref.run dev build"), "{message}");
    }
}
