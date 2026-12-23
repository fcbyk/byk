//! 设置项的地址树：键名、取值类型、默认值与说明。
//!
//! 地址是点号分隔的路径，例如 `lang`。域不在这里：`work` 与 `alias` 固定且不可配置。

use serde_json::Value;

use crate::i18n::{Text, trf};

/// 一个叶子设置项。
#[derive(Debug)]
pub(crate) struct Leaf {
    pub(crate) kind: Kind,
    pub(crate) default: &'static str,
    pub(crate) description: Text,
}

/// 地址树上的一层。
#[derive(Debug)]
pub(crate) enum Node {
    Leaf(Leaf),
    Group {
        description: Text,
        children: &'static [(&'static str, Node)],
    },
}

/// 取值范围。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Enum(&'static [&'static str]),
}

/// 整棵地址树。
pub(crate) const ROOT: Node = Node::Group {
    description: Text {
        en: "byk settings",
        zh: "byk 的设置",
    },
    children: &[(
        "lang",
        Node::Leaf(Leaf {
            kind: Kind::Enum(&["auto", "en", "zh"]),
            default: "auto",
            description: Text {
                en: "Interface language",
                zh: "界面语言",
            },
        }),
    )],
};

/// 一次寻址的结果。
#[derive(Debug)]
pub(crate) enum Target {
    Leaf {
        segments: Vec<String>,
        leaf: &'static Leaf,
    },
    Group {
        segments: Vec<String>,
        description: Text,
        children: &'static [(&'static str, Node)],
    },
}

impl Target {
    pub(crate) fn segments(&self) -> &[String] {
        match self {
            Self::Leaf { segments, .. } | Self::Group { segments, .. } => segments,
        }
    }

    /// 规范化后的完整地址。
    pub(crate) fn path(&self) -> String {
        self.segments().join(".")
    }
}

/// 按点号路径解析。
pub(crate) fn resolve(path: &str) -> Result<Target, String> {
    walk(path)
}

/// 只做结构解析，只看树。
fn walk(path: &str) -> Result<Target, String> {
    if path.is_empty() {
        return Err(invalid(path));
    }
    let segments: Vec<&str> = path.split('.').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Err(invalid(path));
    }

    let mut current: &'static Node = &ROOT;
    let mut seen: Vec<String> = Vec::with_capacity(segments.len());
    let mut index = 0;

    loop {
        match current {
            Node::Group {
                description,
                children,
                ..
            } => {
                if index == segments.len() {
                    return Ok(Target::Group {
                        segments: seen,
                        description: *description,
                        children,
                    });
                }
                let Some(next) = lookup(children, segments[index]) else {
                    return Err(unknown(&seen, segments[index], names(children)));
                };
                seen.push(segments[index].to_string());
                current = next;
                index += 1;
            }
            Node::Leaf(leaf) => {
                if index != segments.len() {
                    return Err(trf!(
                        "Invalid setting: {:?}\nHint: {:?} has no settings below it",
                        "无效设置：{:?}\n提示：{:?} 下面没有设置项",
                        path,
                        seen.join(".")
                    ));
                }
                return Ok(Target::Leaf {
                    segments: seen,
                    leaf,
                });
            }
        }
    }
}

/// 树上的每个叶子，按注册顺序；`render` 与 `--json` 共用。
pub(crate) fn leaves() -> Vec<(String, Target)> {
    let mut leaves = Vec::new();
    collect(&ROOT, &mut Vec::new(), &mut leaves);
    leaves
}

fn collect(node: &'static Node, prefix: &mut Vec<String>, leaves: &mut Vec<(String, Target)>) {
    let Node::Group { children, .. } = node else {
        return;
    };
    for (name, child) in *children {
        prefix.push((*name).to_string());
        match child {
            Node::Leaf(leaf) => leaves.push((
                prefix.join("."),
                Target::Leaf {
                    segments: prefix.clone(),
                    leaf,
                },
            )),
            _ => collect(child, prefix, leaves),
        }
        prefix.pop();
    }
}

/// 某个静态叶子：`lang` 这类。
pub(crate) fn static_leaf(path: &str) -> Option<&'static Leaf> {
    match walk(path).ok()? {
        Target::Leaf { leaf, .. } => Some(leaf),
        _ => None,
    }
}

/// 路径的补全候选。`partial` 是光标前的整词，例如 `lan`。
pub(crate) fn candidates(partial: &str) -> Vec<String> {
    let (prefix, typed) = match partial.rfind('.') {
        Some(index) => (&partial[..=index], &partial[index + 1..]),
        None => ("", partial),
    };

    let bare = prefix.strip_suffix('.').unwrap_or(prefix);
    let target = if bare.is_empty() {
        root()
    } else {
        walk(bare).ok()
    };
    let Some(target) = target else {
        return Vec::new();
    };

    match target {
        Target::Group { children, .. } => children
            .iter()
            .filter(|(name, _)| name.starts_with(typed))
            .map(|(name, node)| {
                let tail = if matches!(node, Node::Leaf(_)) {
                    ""
                } else {
                    "."
                };
                format!("{prefix}{name}{tail}")
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// 某个地址的取值候选：枚举给全部可选值，其余没有候选。
pub(crate) fn value_candidates(path: &str, partial: &str) -> Vec<String> {
    let Ok(target) = walk(path) else {
        return Vec::new();
    };
    let kind = match target {
        Target::Leaf { leaf, .. } => leaf.kind,
        _ => return Vec::new(),
    };
    kind.choices()
        .iter()
        .filter(|choice| choice.starts_with(partial))
        .map(|choice| (*choice).to_string())
        .collect()
}

/// 补全界面上的说明：组、叶子各不相同。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    let dotted = candidate.strip_suffix('.').unwrap_or(candidate);
    if dotted.is_empty() {
        return None;
    }
    match walk(dotted).ok()? {
        Target::Leaf { leaf, .. } => Some(leaf.description.get()),
        Target::Group { description, .. } => Some(description.get()),
    }
}

/// 树根那层，补全空前缀时用。
fn root() -> Option<Target> {
    match &ROOT {
        Node::Group {
            description,
            children,
            ..
        } => Some(Target::Group {
            segments: Vec::new(),
            description: *description,
            children,
        }),
        _ => None,
    }
}

fn lookup<'a>(children: &'a [(&'static str, Node)], name: &str) -> Option<&'a Node> {
    children
        .iter()
        .find(|(child, _)| *child == name)
        .map(|(_, node)| node)
}

fn names<'a>(children: &'a [(&'static str, Node)]) -> impl Iterator<Item = &'static str> + 'a {
    children.iter().map(|(name, _)| *name)
}

fn unknown(seen: &[String], typed: &str, available: impl Iterator<Item = &'static str>) -> String {
    let prefix = if seen.is_empty() {
        String::new()
    } else {
        format!("{}.", seen.join("."))
    };
    let names: Vec<&str> = available.collect();
    let mut message = trf!(
        "Unknown setting: {:?}",
        "未知设置：{:?}",
        format!("{prefix}{typed}")
    );
    match nearest(typed, &names) {
        Some(close) => message.push_str(&trf!(
            "\nHint: did you mean {}?",
            "\n提示：是不是想输入 {}？",
            format!("{prefix}{close}")
        )),
        None if !names.is_empty() => {
            message.push_str(&trf!("\nAvailable: {}", "\n可选：{}", names.join(", ")));
        }
        None => {}
    }
    message
}

/// 打字错误提示：只认一两个字符以内的偏差，避免乱猜。
fn nearest<'a>(typed: &str, candidates: &[&'a str]) -> Option<&'a str> {
    candidates
        .iter()
        .map(|candidate| (*candidate, distance(typed, candidate)))
        .filter(|(_, distance)| *distance <= 2)
        .min_by_key(|(_, distance)| *distance)
        .map(|(candidate, _)| candidate)
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.iter().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let cost = usize::from(left != right);
            let next = (row[j + 1] + 1).min(row[j] + 1).min(previous + cost);
            previous = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

fn invalid(path: &str) -> String {
    trf!(
        "Invalid setting: {:?}\nHint: use a dotted path, e.g. `lang`",
        "无效设置：{:?}\n提示：使用点号分隔的地址，例如 `lang`",
        path
    )
}

impl Kind {
    pub(crate) fn choices(self) -> &'static [&'static str] {
        match self {
            Self::Enum(values) => values,
        }
    }

    /// 写入时的校验与规范化；错误只带“期望什么”，由调用方补上键名。
    pub(crate) fn parse(self, raw: &str) -> Result<Value, String> {
        match self {
            Self::Enum(values) if values.contains(&raw) => Ok(Value::String(raw.to_string())),
            Self::Enum(values) => Err(trf!("Expected: {}", "应为：{}", values.join(", "))),
        }
    }

    /// 读文件时的宽松解析：类型不对、取值不在候选里都算读不懂。
    pub(crate) fn read(self, stored: &Value) -> Result<Value, String> {
        match self {
            Self::Enum(values) => match stored {
                Value::String(text) if values.contains(&text.as_str()) => {
                    Ok(Value::String(text.clone()))
                }
                _ => Err(trf!("Expected: {}", "应为：{}", values.join(", "))),
            },
        }
    }

    pub(crate) fn render(self, value: &Value) -> String {
        match value {
            Value::Null => "none".to_string(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    /// 默认值的规范化 JSON；注册表里写坏了只会在测试里炸。
    pub(crate) fn default_value(self, default: &str) -> Value {
        self.parse(default)
            .unwrap_or_else(|_| panic!("registered default {default:?} does not parse"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_top_level_leaves() {
        let target = resolve("lang").unwrap();
        assert_eq!(target.path(), "lang");
        assert!(matches!(target, Target::Leaf { .. }));
    }

    #[test]
    fn domains_are_not_settings_anymore() {
        for path in ["domains", "domains.alias.path", "domains.proj.merge"] {
            let error = resolve(path).unwrap_err();
            assert!(error.contains("Unknown setting"), "{path}: {error}");
        }
    }

    #[test]
    fn rejects_bad_paths() {
        for path in ["", "lang.", ".lang", "lang..x", "lang.extra"] {
            assert!(resolve(path).is_err(), "{path}");
        }
    }

    #[test]
    fn suggests_a_close_name() {
        let error = resolve("lng").unwrap_err();
        assert!(error.contains("did you mean lang?"), "{error}");

        let error = resolve("banner").unwrap_err();
        assert!(error.contains("Available: lang"), "{error}");
    }

    #[test]
    fn messages_follow_the_ui_language() {
        crate::i18n::set(crate::i18n::Lang::Zh);

        let error = resolve("lng").unwrap_err();
        assert!(error.contains("未知设置"), "{error}");
        assert!(error.contains("是不是想输入 lang？"), "{error}");

        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn leaves_are_listed_in_registry_order() {
        let paths: Vec<String> = leaves().into_iter().map(|(path, _)| path).collect();
        assert_eq!(paths, vec!["lang"]);
    }

    #[test]
    fn completion_walks_the_tree() {
        assert_eq!(candidates(""), vec!["lang"]);
        assert_eq!(candidates("lan"), vec!["lang"]);
        assert!(candidates("lang.").is_empty());
    }

    #[test]
    fn values_complete_only_for_choices() {
        assert_eq!(value_candidates("lang", ""), vec!["auto", "en", "zh"]);
        assert_eq!(value_candidates("lang", "e"), vec!["en"]);
    }

    #[test]
    fn describes_groups_and_leaves() {
        assert_eq!(describe("lang"), Some("Interface language"));
        assert_eq!(describe("domains."), None);
        assert_eq!(describe("nope"), None);
    }
}
