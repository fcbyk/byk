//! 设置项的地址树：键名、可选值、默认值与说明。
//!
//! 地址是点号分隔的路径，如 `net.github`；整棵树是静态的，只有分组与叶子。

use serde_json::Value;

use crate::i18n::{Text, trf};

/// 一个叶子设置项：从固定候选里选一个。
#[derive(Debug)]
pub(crate) struct Leaf {
    pub(crate) choices: &'static [&'static str],
    pub(crate) default: &'static str,
    pub(crate) description: Text,
}

impl Leaf {
    pub(crate) fn default_value(&self) -> Value {
        Value::String(self.default.to_string())
    }

    /// 写入时的校验；错误只带“期望什么”，由调用方补上键名。
    pub(crate) fn parse(&self, raw: &str) -> Result<Value, String> {
        if self.choices.contains(&raw) {
            Ok(Value::String(raw.to_string()))
        } else {
            Err(trf!("Expected: {}", "应为：{}", self.choices.join(", ")))
        }
    }

    /// 读文件时的宽松解析：取值不在候选里算读不懂。
    pub(crate) fn read(&self, stored: &Value) -> Result<Value, String> {
        match stored {
            Value::String(text) if self.choices.contains(&text.as_str()) => {
                Ok(Value::String(text.clone()))
            }
            _ => Err(trf!("Expected: {}", "应为：{}", self.choices.join(", "))),
        }
    }

    pub(crate) fn render(&self, value: &Value) -> String {
        match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }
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

/// 整棵地址树。
pub(crate) const ROOT: Node = Node::Group {
    description: Text {
        en: "byk settings",
        zh: "byk 的设置",
    },
    children: &[
        (
            "lang",
            Node::Leaf(Leaf {
                choices: &["auto", "en", "zh"],
                default: "auto",
                description: Text {
                    en: "Interface language",
                    zh: "界面语言",
                },
            }),
        ),
        (
            "net",
            Node::Group {
                description: Text {
                    en: "How byk reaches the network",
                    zh: "byk 访问网络的方式",
                },
                children: &[(
                    "github",
                    Node::Leaf(Leaf {
                        choices: &["direct", "ghproxy"],
                        default: "direct",
                        description: Text {
                            en: "How byk reaches GitHub files (gh-proxy is a mirror in mainland China)",
                            zh: "byk 获取 GitHub 文件的方式（gh-proxy 是中国大陆可用的镜像）",
                        },
                    }),
                )],
            },
        ),
    ],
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
            Node::Group { .. } => collect(child, prefix, leaves),
        }
        prefix.pop();
    }
}

/// 某个静态叶子：`net.github` 这类。
pub(crate) fn static_leaf(path: &str) -> Option<&'static Leaf> {
    match walk(path).ok()? {
        Target::Leaf { leaf, .. } => Some(leaf),
        Target::Group { .. } => None,
    }
}

/// 路径的补全候选。`partial` 是光标前的整词，可能是 `net.g`。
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
        Target::Leaf { .. } => Vec::new(),
    }
}

/// 某个地址的取值候选：枚举给全部可选值，其余没有候选。
pub(crate) fn value_candidates(path: &str, partial: &str) -> Vec<String> {
    let Ok(Target::Leaf { leaf, .. }) = walk(path) else {
        return Vec::new();
    };
    leaf.choices
        .iter()
        .filter(|choice| choice.starts_with(partial))
        .map(|choice| (*choice).to_string())
        .collect()
}

/// 补全界面上的说明：组与叶子各不相同。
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
        } => Some(Target::Group {
            segments: Vec::new(),
            description: *description,
            children,
        }),
        Node::Leaf(_) => None,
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
        "Invalid setting: {:?}\nHint: use a dotted path, e.g. `net.github`",
        "无效设置：{:?}\n提示：使用点号分隔的地址，例如 `net.github`",
        path
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_top_level_leaves() {
        let target = resolve("net.github").unwrap();
        assert_eq!(target.path(), "net.github");
        assert!(matches!(target, Target::Leaf { .. }));
    }

    #[test]
    fn group_alone_is_a_target_but_not_a_value() {
        let target = resolve("net").unwrap();
        assert!(matches!(target, Target::Group { .. }));
    }

    #[test]
    fn rejects_bad_paths() {
        for path in ["", "net.", ".net", "net..github"] {
            assert!(resolve(path).is_err(), "{path}");
        }
        let error = resolve("net.github.extra").unwrap_err();
        assert!(
            error.contains("Hint: \"net.github\" has no settings below it"),
            "{error}"
        );
    }

    #[test]
    fn domains_are_not_settings() {
        let error = resolve("domains.proj.path").unwrap_err();
        assert!(error.contains("Unknown setting"), "{error}");
    }

    #[test]
    fn suggests_a_close_name() {
        let error = resolve("net.githb").unwrap_err();
        assert!(error.contains("did you mean net.github?"), "{error}");

        let error = resolve("banner").unwrap_err();
        assert!(error.contains("Available: lang, net"), "{error}");
    }

    #[test]
    fn messages_follow_the_ui_language() {
        crate::i18n::set(crate::i18n::Lang::Zh);

        let error = resolve("net.githb").unwrap_err();
        assert!(error.contains("未知设置"), "{error}");
        assert!(error.contains("是不是想输入 net.github？"), "{error}");

        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn leaves_are_listed_in_registry_order() {
        let paths: Vec<String> = leaves().into_iter().map(|(path, _)| path).collect();
        assert_eq!(paths, vec!["lang", "net.github"]);
    }

    #[test]
    fn completion_walks_the_tree() {
        assert_eq!(candidates(""), vec!["lang", "net."]);
        assert_eq!(candidates("net."), vec!["net.github"]);
        assert_eq!(candidates("net.g"), vec!["net.github"]);
        assert!(candidates("net.github.").is_empty());
    }

    #[test]
    fn values_complete_only_for_choices() {
        assert_eq!(
            value_candidates("net.github", ""),
            vec!["direct", "ghproxy"]
        );
        assert_eq!(value_candidates("lang", "z"), vec!["zh"]);
        assert!(value_candidates("nope", "").is_empty());
    }

    #[test]
    fn describes_groups_and_leaves() {
        assert_eq!(describe("net."), Some("How byk reaches the network"));
        assert_eq!(
            describe("net.github"),
            Some("How byk reaches GitHub files (gh-proxy is a mirror in mainland China)")
        );
        assert_eq!(describe("command"), None);
        assert_eq!(describe("domains."), None);
        assert_eq!(describe("nope"), None);
    }

    #[test]
    fn reads_are_lenient_about_json_types() {
        let leaf = static_leaf("net.github").unwrap();
        assert_eq!(
            leaf.read(&serde_json::json!("ghproxy")).unwrap(),
            Value::String("ghproxy".into())
        );
        assert!(leaf.read(&serde_json::json!(5)).is_err());
        assert!(leaf.read(&serde_json::json!("b")).is_err());
    }
}
