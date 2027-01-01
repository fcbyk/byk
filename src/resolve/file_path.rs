//! 文件作用域 key 的遍历：沿别名树按空格段下钻。

use std::collections::HashMap;

use serde_json::Value;

use crate::model::{AliasFile, Description, MergedConfig, MergedNode, Mode, ResolvedAlias};
use crate::resolve::{
    apply_inherited, is_alias_value, parse_paths, to_alias_definition, to_alias_value,
};

/// 遍历的落点：叶子（可执行）或分组（列子别名）。
pub(crate) enum FilePathTarget {
    Leaf {
        resolved: ResolvedAlias,
        display_source: String,
        /// 命中的别名路径，点连接（`dev.build`）；文件 key 由调用方补。
        key: String,
        remaining: Vec<String>,
    },
    Group {
        /// 命中的路径段；文件 key 由调用方补在前面。
        path: Vec<String>,
        children: MergedConfig,
    },
}

/// 遍历失败的原因。路径段以空格分隔，与命令行写法一致。
pub(crate) enum FilePathError {
    /// `path` 含没找到的那一段，`siblings` 是它所在层的直接子 key，用来给建议。
    NotFound {
        path: Vec<String>,
        siblings: Vec<String>,
    },
    Reserved {
        path: Vec<String>,
    },
    /// 值既不是别名也不是分组。
    Invalid,
}

/// 沿 key 段下钻文件别名树，最长前缀匹配、遇叶子即停。
///
/// 叶子与分组互斥，所以「停在哪」没有歧义：停在叶子时剩下的词是参数，
/// 停在分组时继续下钻。只有保留元数据字段不可寻址。
pub(crate) fn resolve_file_path(
    file: &AliasFile,
    tokens: &[String],
) -> Result<FilePathTarget, FilePathError> {
    let mut current: &Value = &Value::Object(file.aliases.clone());
    let mut group_cwd: Option<&str> = None;
    let mut group_mode: Option<Mode> = None;
    let mut group_paths: Option<Vec<String>> = None;
    let mut consumed: Vec<String> = Vec::new();

    for (i, token) in tokens.iter().enumerate() {
        if is_alias_value(current) {
            let (resolved, display_source, key) =
                build_leaf(file, current, &consumed, group_cwd, group_mode, group_paths)
                    .ok_or(FilePathError::Invalid)?;
            return Ok(FilePathTarget::Leaf {
                resolved,
                display_source,
                key,
                remaining: tokens[i..].to_vec(),
            });
        }

        let obj = current.as_object().ok_or(FilePathError::Invalid)?;

        // 沿路径累积分组级 --cwd / --mode / --paths，子级覆盖父级。
        if let Some(c) = obj.get("--cwd").and_then(|v| v.as_str()) {
            group_cwd = Some(c);
        }
        if let Some(v) = obj.get("--mode") {
            group_mode = Some(Mode::from_json(v));
        }
        if let Some(paths) = obj.get("--paths").and_then(parse_paths) {
            group_paths = Some(paths);
        }

        if crate::resolve::is_metadata_key(token) {
            return Err(FilePathError::Reserved {
                path: extended(&consumed, token),
            });
        }

        match obj.get(token) {
            Some(next) => {
                current = next;
                consumed.push(token.clone());
            }
            None => {
                return Err(FilePathError::NotFound {
                    path: extended(&consumed, token),
                    siblings: child_keys(obj),
                });
            }
        }
    }

    if is_alias_value(current) {
        let (resolved, display_source, key) =
            build_leaf(file, current, &consumed, group_cwd, group_mode, group_paths)
                .ok_or(FilePathError::Invalid)?;
        return Ok(FilePathTarget::Leaf {
            resolved,
            display_source,
            key,
            remaining: Vec::new(),
        });
    }

    let node = current.as_object().ok_or(FilePathError::Invalid)?;
    let children = build_group_children(file, node, &consumed, group_cwd, group_mode, group_paths);
    Ok(FilePathTarget::Group {
        path: consumed,
        children,
    })
}

fn extended(consumed: &[String], token: &str) -> Vec<String> {
    let mut path = consumed.to_vec();
    path.push(token.to_string());
    path
}

/// 可寻址的子 key；只排除保留元数据字段。
fn child_keys(object: &serde_json::Map<String, Value>) -> Vec<String> {
    object
        .keys()
        .filter(|key| !crate::resolve::is_metadata_key(key))
        .cloned()
        .collect()
}

/// 文件 key 与路径段拼成点号形式：`work@ops.deploy.prod`。
fn path_joined(file: &AliasFile, consumed: &[String]) -> String {
    if consumed.is_empty() {
        file.key.clone()
    } else {
        format!("{}.{}", file.key, consumed.join("."))
    }
}

fn build_leaf(
    file: &AliasFile,
    current: &Value,
    consumed: &[String],
    group_cwd: Option<&str>,
    group_mode: Option<Mode>,
    group_paths: Option<Vec<String>>,
) -> Option<(ResolvedAlias, String, String)> {
    let value = to_alias_value(current)?;
    let effective_cwd = group_cwd.or(file.inherited_cwd.as_deref());
    let effective_mode = group_mode.or(file.inherited_mode);
    let value = apply_inherited(value, effective_cwd, effective_mode);
    let definition = to_alias_definition(&value);
    let effective_paths = current
        .as_object()
        .and_then(|obj| obj.get("--paths"))
        .and_then(parse_paths)
        .or(group_paths)
        .unwrap_or_else(|| file.inherited_paths.clone());
    Some((
        ResolvedAlias {
            definition,
            source: file.key.clone(),
            source_path: Some(file.path.clone()),
            paths: effective_paths,
            untrusted: file.untrusted,
        },
        path_joined(file, consumed),
        consumed.join("."),
    ))
}

/// 把分组子树转成 help 渲染需要的 `MergedConfig`。
///
/// 文件作用域可见全部别名，`--private` 不在这里过滤。
fn build_group_children(
    file: &AliasFile,
    object: &serde_json::Map<String, Value>,
    consumed: &[String],
    inherited_cwd: Option<&str>,
    inherited_mode: Option<Mode>,
    inherited_paths: Option<Vec<String>>,
) -> MergedConfig {
    let group_cwd = object
        .get("--cwd")
        .and_then(|v| v.as_str())
        .or(inherited_cwd);
    let group_mode = object.get("--mode").map(Mode::from_json).or(inherited_mode);
    let group_paths = object
        .get("--paths")
        .and_then(parse_paths)
        .or(inherited_paths);

    let mut children = HashMap::new();
    for (key, value) in object {
        if crate::resolve::is_metadata_key(key) {
            continue;
        }

        let mut child_consumed = consumed.to_vec();
        child_consumed.push(key.clone());

        if is_alias_value(value) {
            let Some((resolved, _, _)) = build_leaf(
                file,
                value,
                &child_consumed,
                group_cwd,
                group_mode,
                group_paths.clone(),
            ) else {
                continue;
            };
            children.insert(
                key.clone(),
                MergedNode {
                    alias: Some(resolved),
                    ..Default::default()
                },
            );
        } else if let Value::Object(inner) = value {
            children.insert(
                key.clone(),
                MergedNode {
                    alias: None,
                    children: build_group_children(
                        file,
                        inner,
                        &child_consumed,
                        group_cwd,
                        group_mode,
                        group_paths.clone(),
                    ),
                    description: inner.get("--desc").and_then(Description::from_json),
                    ..Default::default()
                },
            );
        }
    }
    children
}
