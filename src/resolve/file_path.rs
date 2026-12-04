//! 文件作用域 key 的精确遍历：点号拆段后沿别名树下钻。

use std::collections::HashMap;

use serde_json::Value;

use crate::model::{AliasFile, MergedConfig, MergedNode, Mode, ResolvedAlias};
use crate::resolve::{
    apply_inherited, is_alias_value, parse_paths, to_alias_definition, to_alias_value,
};

/// 精确遍历的落点：叶子（可执行）或分组（列子别名）。
pub(crate) enum FilePathTarget {
    Leaf {
        resolved: ResolvedAlias,
        display_source: String,
        remaining: Vec<String>,
    },
    Group {
        /// 命中的完整路径，空格分隔。
        path: String,
        /// 分组下的直接子节点表，供 help 渲染。
        children: MergedConfig,
    },
}

/// 沿 key 段下钻文件别名树。
///
/// 每段取子节点；提前遇到叶子说明 key 没有消费完，`remaining` 留给调用方判定。
/// `$` 开头的段是保留字段，不可寻址。
pub(crate) fn resolve_file_path(
    file: &AliasFile,
    tokens: &[String],
) -> Result<FilePathTarget, String> {
    let mut current: &Value = &Value::Object(file.aliases.clone());
    let mut group_cwd: Option<&str> = None;
    let mut group_mode: Option<Mode> = None;
    let mut group_paths: Option<Vec<String>> = None;
    let mut consumed: Vec<String> = Vec::new();

    for (i, token) in tokens.iter().enumerate() {
        if is_alias_value(current) {
            let (resolved, display_source) =
                build_leaf(file, current, &consumed, group_cwd, group_mode, group_paths)
                    .ok_or_else(|| "alias value could not be parsed".to_string())?;
            return Ok(FilePathTarget::Leaf {
                resolved,
                display_source,
                remaining: tokens[i..].to_vec(),
            });
        }

        let obj = current
            .as_object()
            .ok_or_else(|| "alias path is neither a leaf nor a group".to_string())?;

        // 沿路径累积分组级 $cwd / $mode / $paths，子级覆盖父级。
        if let Some(c) = obj.get("$cwd").and_then(|v| v.as_str()) {
            group_cwd = Some(c);
        }
        if let Some(v) = obj.get("$mode") {
            group_mode = Some(Mode::from_json(v));
        }
        if let Some(paths) = obj.get("$paths").and_then(parse_paths) {
            group_paths = Some(paths);
        }

        if token.starts_with('$') {
            return Err(format!(
                "Not an alias (reserved $ field): {}",
                key_joined(file, &consumed, Some(token))
            ));
        }

        match obj.get(token) {
            Some(next) => {
                current = next;
                consumed.push(token.clone());
            }
            None => {
                return Err(format!(
                    "Alias not found: {}",
                    key_joined(file, &consumed, Some(token))
                ));
            }
        }
    }

    if is_alias_value(current) {
        let (resolved, display_source) =
            build_leaf(file, current, &consumed, group_cwd, group_mode, group_paths)
                .ok_or_else(|| "alias value could not be parsed".to_string())?;
        return Ok(FilePathTarget::Leaf {
            resolved,
            display_source,
            remaining: Vec::new(),
        });
    }

    let node = current
        .as_object()
        .ok_or_else(|| "alias path is neither a leaf nor a group".to_string())?;
    let children = build_group_children(file, node, &consumed, group_cwd, group_mode, group_paths);
    Ok(FilePathTarget::Group {
        path: key_joined(file, &consumed, None),
        children,
    })
}

/// 用文件名 key 与已消费段拼出完整路径：文件空间是空格下钻，展示也用空格。
fn key_joined(file: &AliasFile, consumed: &[String], next: Option<&str>) -> String {
    let mut segments = consumed.to_vec();
    if let Some(next) = next {
        segments.push(next.to_string());
    }
    if segments.is_empty() {
        file.key.clone()
    } else {
        format!("{} {}", file.key, segments.join(" "))
    }
}

fn build_leaf(
    file: &AliasFile,
    current: &Value,
    consumed: &[String],
    group_cwd: Option<&str>,
    group_mode: Option<Mode>,
    group_paths: Option<Vec<String>>,
) -> Option<(ResolvedAlias, String)> {
    let value = to_alias_value(current)?;
    let effective_cwd = group_cwd.or(file.inherited_cwd.as_deref());
    let effective_mode = group_mode.or(file.inherited_mode);
    let value = apply_inherited(value, effective_cwd, effective_mode);
    let definition = to_alias_definition(&value);
    let effective_paths = current
        .as_object()
        .and_then(|obj| obj.get("$paths"))
        .and_then(parse_paths)
        .or(group_paths)
        .unwrap_or_else(|| file.inherited_paths.clone());
    Some((
        ResolvedAlias {
            definition,
            source: file.key.clone(),
            source_path: Some(file.path.clone()),
            paths: effective_paths,
        },
        key_joined(file, consumed, None),
    ))
}

/// 把分组子树转成 help 渲染需要的 `MergedConfig`。
///
/// 文件作用域可见全部别名，`$private` 不在这里过滤。
fn build_group_children(
    file: &AliasFile,
    object: &serde_json::Map<String, Value>,
    consumed: &[String],
    inherited_cwd: Option<&str>,
    inherited_mode: Option<Mode>,
    inherited_paths: Option<Vec<String>>,
) -> MergedConfig {
    let group_cwd = object
        .get("$cwd")
        .and_then(|v| v.as_str())
        .or(inherited_cwd);
    let group_mode = object.get("$mode").map(Mode::from_json).or(inherited_mode);
    let group_paths = object
        .get("$paths")
        .and_then(parse_paths)
        .or(inherited_paths);

    let mut children = HashMap::new();
    for (key, value) in object {
        if key.starts_with('$') {
            continue;
        }

        let mut child_consumed = consumed.to_vec();
        child_consumed.push(key.clone());

        if is_alias_value(value) {
            let Some((resolved, _)) = build_leaf(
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
                    description: inner
                        .get("$desc")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    ..Default::default()
                },
            );
        }
    }
    children
}
