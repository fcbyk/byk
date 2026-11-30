//! 把合并后的别名配置渲染成对齐的终端展示行（CJK 宽度对齐 + 终端宽度感知换行）。
//!
//! 分组只占一行（描述或 `Alias group` + `#N`），叶子显示命令；同层名字按显示宽度对齐。

use colored::Colorize;
use std::collections::HashMap;

use crate::model::MergedConfig;
use crate::resolve::{alias_display_text, count_direct_aliases};
use crate::utils::display;

pub fn render(merged: &MergedConfig) {
    let lines = render_lines(merged);
    if lines.is_empty() {
        return;
    }

    println!();
    println!("{}", "Aliases:".green().bold());
    for line in &lines {
        println!("{}", line);
    }
}

pub(crate) fn render_lines(merged: &MergedConfig) -> Vec<String> {
    let mut entries = Vec::new();
    collect_entries(merged, 2, &mut entries);
    render_entries(&entries)
}

/// 一条渲染单元：分组名（不可执行，显示 `$description` 或 `Alias group` + 计数）或叶子（名字 + 展示文本）。
enum Entry {
    Group {
        indent: usize,
        name: String,
        count: usize,
        description: Option<String>,
    },
    Leaf {
        indent: usize,
        name: String,
        text: String,
    },
}

/// 收集顶层节点，按 key 排序。分组只显示一行摘要：有 `$description` 用描述，
/// 否则用 `Alias group`，计数只统计直接子别名。
fn collect_entries(merged: &MergedConfig, indent: usize, out: &mut Vec<Entry>) {
    let mut keys: Vec<&String> = merged.keys().collect();
    keys.sort();
    for key in keys {
        let node = &merged[key];
        if node.children.is_empty() {
            if let Some(alias) = &node.alias {
                out.push(Entry::Leaf {
                    indent,
                    name: key.clone(),
                    text: alias_display_text(alias),
                });
            }
        } else {
            out.push(Entry::Group {
                indent,
                name: key.clone(),
                count: count_direct_aliases(node),
                description: node.description.clone(),
            });
        }
    }
}

/// 叶子/分组混合渲染：名字统一按显示宽度对齐（分组与叶子同一列），
/// 文本超宽按终端宽度换行。
fn render_entries(entries: &[Entry]) -> Vec<String> {
    // 各缩进层级名字的最大显示宽度（分组与叶子一起参与对齐）
    let mut name_width: HashMap<usize, usize> = HashMap::new();
    for entry in entries {
        let (indent, name) = match entry {
            Entry::Group { indent, name, .. } => (indent, name),
            Entry::Leaf { indent, name, .. } => (indent, name),
        };
        let width = display::get_display_width(name);
        name_width
            .entry(*indent)
            .and_modify(|m| *m = (*m).max(width))
            .or_insert(width);
    }

    let terminal_width = display::get_terminal_width() as usize;

    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            Entry::Group {
                indent,
                name,
                count,
                description,
            } => {
                let text = description
                    .clone()
                    .unwrap_or_else(|| "Alias group".to_string());
                let suffix = format!("#{}", count);
                push_name_line(
                    &mut lines,
                    *indent,
                    name,
                    &text,
                    Some(&suffix),
                    &name_width,
                    terminal_width,
                );
            }
            Entry::Leaf { indent, name, text } => {
                push_name_line(
                    &mut lines,
                    *indent,
                    name,
                    text,
                    None,
                    &name_width,
                    terminal_width,
                );
            }
        }
    }
    lines
}

/// 渲染一行「名字 + 文本」：名字统一着色为青色粗体（分组与叶子一致），
/// 名字按同层最大显示宽度补齐，文本超宽按终端宽度换行。
/// `suffix`（如 `#4`）作为浅色计数后缀，始终位于整行文本末尾。
fn push_name_line(
    lines: &mut Vec<String>,
    indent: usize,
    name: &str,
    text: &str,
    suffix: Option<&str>,
    name_width: &HashMap<usize, usize>,
    terminal_width: usize,
) {
    let max_name = name_width.get(&indent).copied().unwrap_or(0);
    let width = display::get_display_width(name);
    let padding = " ".repeat(max_name.saturating_sub(width));
    let colored = name.cyan().bold();
    let separator = "  ";
    let name_and_sep_width = max_name + separator.len();
    let max_text = if terminal_width > indent + name_and_sep_width {
        terminal_width - indent - name_and_sep_width
    } else {
        usize::MAX
    };

    // 原始（无色）完整文本：基础文本 + 可选计数后缀。
    let raw_full = match suffix {
        Some(s) => format!("{} {}", text, s),
        None => text.to_string(),
    };

    if max_text == usize::MAX || display::get_display_width(&raw_full) <= max_text {
        let body = match suffix {
            Some(s) => format!("{} {}", text, s.dimmed()),
            None => text.to_string(),
        };
        lines.push(format!(
            "{}{}{}{}{}",
            " ".repeat(indent),
            colored,
            padding,
            separator,
            body
        ));
        return;
    }

    // 超宽：按原始文本折行，再把行尾的黄色计数后缀着色。
    let wrapped = display::wrap_text(&raw_full, max_text);
    if wrapped.is_empty() {
        return;
    }
    let mut iter = wrapped.into_iter();
    let first = iter.next().expect("wrapped 非空");
    lines.push(format!(
        "{}{}{}{}{}",
        " ".repeat(indent),
        colored,
        padding,
        separator,
        first
    ));
    let mut rest: Vec<String> = iter.collect();
    if let Some(s) = suffix {
        // 计数后缀一定是最后一行末尾的字符。
        if let Some(last) = rest.last_mut()
            && last.ends_with(s)
        {
            let cut = last.len() - s.len();
            *last = format!("{}{}", &last[..cut], s.dimmed());
        }
    }
    for text_line in rest {
        lines.push(format!(
            "{}{}",
            " ".repeat(indent + name_and_sep_width),
            text_line
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AliasValue, MergedNode, ResolvedAlias};
    use crate::resolve::to_alias_definition;
    use std::collections::HashMap;

    /// 去除 ANSI 转义码，方便断言。
    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next(); // skip ESC
                if chars.peek() == Some(&'[') {
                    chars.next(); // skip '['
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    fn make_resolved_alias(cmd: &str) -> ResolvedAlias {
        ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Str(cmd.into())),
            source: "work@test".into(),
            source_path: None,
            paths: Vec::new(),
        }
    }

    fn make_resolved_alias_with_cwd(cmd: &str, cwd: &str) -> ResolvedAlias {
        ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Meta {
                cmd: cmd.into(),
                cwd: Some(cwd.into()),
                mode: None,
                description: None,
                recursive: None,
            }),
            source: "work@test".into(),
            source_path: None,
            paths: Vec::new(),
        }
    }

    /// 插入一个顶层别名。
    fn insert_alias(merged: &mut MergedConfig, key: &str, cmd: &str) {
        let node = MergedNode {
            alias: Some(make_resolved_alias(cmd)),
            ..Default::default()
        };
        merged.insert(key.into(), node);
    }

    /// 插入嵌套别名，如 `ns.cmd`。
    fn insert_nested_alias(merged: &mut MergedConfig, ns: &str, key: &str, cmd: &str) {
        let entry = merged.entry(ns.into()).or_default();
        let node = MergedNode {
            alias: Some(make_resolved_alias(cmd)),
            ..Default::default()
        };
        entry.children.insert(key.into(), node);
    }

    /// 渲染并剥离颜色码，得到可断言的纯文本行。
    fn format_lines(merged: &MergedConfig) -> Vec<String> {
        render_lines(merged)
            .iter()
            .map(|line| strip_ansi(line))
            .collect()
    }

    #[test]
    fn alias_format_lines_empty() {
        let merged: MergedConfig = HashMap::new();
        assert!(format_lines(&merged).is_empty());
    }

    #[test]
    fn alias_format_lines_single_alias() {
        let mut merged: MergedConfig = HashMap::new();
        insert_alias(&mut merged, "greet", "echo hello");
        let result = format_lines(&merged);
        assert_eq!(result, vec!["  greet  echo hello"]);
    }

    #[test]
    fn alias_format_lines_multiple_sorted() {
        let mut merged: MergedConfig = HashMap::new();
        insert_alias(&mut merged, "zzz", "cmd-z");
        insert_alias(&mut merged, "aaa", "cmd-a");
        insert_alias(&mut merged, "mmm", "cmd-m");
        let result = format_lines(&merged);
        assert_eq!(
            result,
            vec![
                "  aaa  cmd-a".to_string(),
                "  mmm  cmd-m".to_string(),
                "  zzz  cmd-z".to_string(),
            ]
        );
    }

    #[test]
    fn alias_format_lines_nested() {
        let mut merged: MergedConfig = HashMap::new();
        insert_nested_alias(&mut merged, "ns", "cmd", "echo nested");
        let result = format_lines(&merged);
        assert_eq!(result, vec!["  ns  Alias group #1".to_string()]);
    }

    #[test]
    fn alias_format_lines_group_and_leaf_mixed() {
        let mut merged: MergedConfig = HashMap::new();
        insert_alias(&mut merged, "build", "make build");
        insert_nested_alias(&mut merged, "deploy", "dev", "deploy-dev.sh");
        insert_nested_alias(&mut merged, "deploy", "prod", "deploy-prod.sh");
        let result = format_lines(&merged);
        assert_eq!(
            result,
            vec![
                "  build   make build".to_string(),
                "  deploy  Alias group #2".to_string(),
            ]
        );
    }

    #[test]
    fn alias_format_group_with_description() {
        let mut merged: MergedConfig = HashMap::new();
        insert_nested_alias(&mut merged, "win", "创建目录", "cmd /c mkdir");
        if let Some(node) = merged.get_mut("win") {
            node.description = Some("创建软链接，需要管理员权限".into());
        }
        let result = format_lines(&merged);
        assert_eq!(
            result,
            vec!["  win  创建软链接，需要管理员权限 #1".to_string()]
        );
    }

    #[test]
    fn alias_format_lines_deeply_nested() {
        let mut merged: MergedConfig = HashMap::new();
        let leaf = MergedNode {
            alias: Some(make_resolved_alias("run leaf")),
            ..Default::default()
        };
        let mut mid = MergedNode::default();
        mid.children.insert("leaf".into(), leaf);
        let mut root = MergedNode::default();
        root.children.insert("mid".into(), mid);
        merged.insert("top".into(), root);
        let result = format_lines(&merged);
        // 只统计直接子别名：top 的直接子节点只有分组 mid（无别名），故为 0。
        assert_eq!(result, vec!["  top  Alias group #0".to_string()]);
    }

    #[test]
    fn alias_format_counts_direct_aliases_excluding_nested_group() {
        let mut merged: MergedConfig = HashMap::new();
        insert_nested_alias(
            &mut merged,
            "发布",
            "更新版本号",
            "python3 scripts/release.py",
        );
        insert_nested_alias(&mut merged, "发布", "上传到PyPI", "twine upload dist/*");
        // maturin 是嵌套分组：其下还有一个叶子，但不算入「发布」的直接子别名计数。
        let publish = merged.entry("发布".into()).or_default();
        let mut maturin = MergedNode::default();
        maturin.children.insert(
            "打包arm".into(),
            MergedNode {
                alias: Some(make_resolved_alias("maturin build")),
                ..Default::default()
            },
        );
        publish.children.insert("maturin".into(), maturin);
        let result = format_lines(&merged);
        assert_eq!(result, vec!["  发布  Alias group #2".to_string()]);
    }

    #[test]
    fn alias_format_lines_with_cwd_suffix() {
        let mut merged: MergedConfig = HashMap::new();
        let node = MergedNode {
            alias: Some(make_resolved_alias_with_cwd(
                "npm run build",
                "/path/to/project",
            )),
            ..Default::default()
        };
        merged.insert("build".into(), node);
        let result = format_lines(&merged);
        assert_eq!(result.len(), 1);
        assert!(result[0].contains("npm run build"));
        assert!(result[0].contains("(/path/to/project)"));
    }

    #[test]
    fn alias_format_lines_key_aligned() {
        let mut merged: MergedConfig = HashMap::new();
        insert_alias(&mut merged, "a", "cmd-a");
        insert_alias(&mut merged, "verylongkey", "cmd-long");
        let result = format_lines(&merged);
        // "a" 应补齐到和 "verylongkey" 相同的宽度
        assert_eq!(result.len(), 2);
        let a_line = result.iter().find(|l| l.contains("cmd-a")).unwrap();
        let long_line = result.iter().find(|l| l.contains("cmd-long")).unwrap();
        // 两行的命令起始位置应该对齐
        let a_prefix_len = a_line.find("cmd-a").unwrap();
        let long_prefix_len = long_line.find("cmd-long").unwrap();
        assert_eq!(a_prefix_len, long_prefix_len);
    }

    #[test]
    fn alias_format_with_description() {
        let mut merged: MergedConfig = HashMap::new();
        let node = MergedNode {
            alias: Some(ResolvedAlias {
                definition: to_alias_definition(&AliasValue::Meta {
                    cmd: "echo hello".into(),
                    cwd: None,
                    mode: None,
                    description: Some("Say hello".into()),
                    recursive: None,
                }),
                source: "work@test".into(),
                source_path: None,
                paths: Vec::new(),
            }),
            ..Default::default()
        };
        merged.insert("greet".into(), node);
        let result = format_lines(&merged);
        assert_eq!(result.len(), 1);
        assert!(result[0].contains("Say hello"));
    }

    #[test]
    fn alias_format_with_description_omits_cwd_suffix() {
        let mut merged: MergedConfig = HashMap::new();
        let node = MergedNode {
            alias: Some(ResolvedAlias {
                definition: to_alias_definition(&AliasValue::Meta {
                    cmd: "venv/bin/sprout".into(),
                    cwd: Some("/path/to/project".into()),
                    mode: None,
                    description: Some("A general-purpose AI agent".into()),
                    recursive: None,
                }),
                source: "work@test".into(),
                source_path: None,
                paths: Vec::new(),
            }),
            ..Default::default()
        };
        merged.insert("sprout".into(), node);
        let result = format_lines(&merged);
        assert_eq!(result.len(), 1);
        assert!(result[0].contains("A general-purpose AI agent"));
        assert!(!result[0].contains("/path/to/project"));
    }
}
