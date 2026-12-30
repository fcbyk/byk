//! 设置项的地址树：键名、取值类型、默认值与说明。
//!
//! 地址是点号分隔的路径，如 `net.github`；整棵树是静态的，只有分组与叶子。

use serde_json::Value;

use crate::i18n::trf;

/// 一个叶子设置项的取值类型与默认值。
#[derive(Debug)]
pub(crate) enum Leaf {
    /// 从固定候选里选一个。
    Options {
        options: &'static [&'static str],
        default: &'static str,
    },
    /// 非空字符串；目录校验与规范化由使用方负责。
    Path,
}

/// 地址树上的一层。
#[derive(Debug)]
pub(crate) enum Node {
    Leaf(Leaf),
    Group {
        children: &'static [(&'static str, Node)],
    },
}

/// 整棵地址树。
pub(crate) const ROOT: Node = Node::Group {
    children: &[
        (
            "alias",
            Node::Group {
                children: &[("base", Node::Leaf(Leaf::Path))],
            },
        ),
        (
            "lang",
            Node::Leaf(Leaf::Options {
                options: &["auto", "en", "zh"],
                default: "auto",
            }),
        ),
        (
            "net",
            Node::Group {
                children: &[(
                    "github",
                    Node::Leaf(Leaf::Options {
                        options: &["direct", "ghproxy"],
                        default: "direct",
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
            Node::Group { children } => {
                if index == segments.len() {
                    return Ok(Target::Group {
                        segments: seen,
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

/// 静态叶子：`net.github` 这类。
pub(crate) fn static_leaf(path: &str) -> Option<&'static Leaf> {
    match walk(path).ok()? {
        Target::Leaf { leaf, .. } => Some(leaf),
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
        "Invalid setting: {:?}\nHint: use a dotted path, e.g. `net.github`",
        "无效设置：{:?}\n提示：使用点号分隔的地址，例如 `net.github`",
        path
    )
}

impl Leaf {
    /// 写入时的校验与规范化；错误只带“期望什么”，由调用方补上键名。
    pub(crate) fn parse(&self, raw: &str) -> Result<Value, String> {
        match self {
            Self::Options { options, .. } => {
                if options.contains(&raw) {
                    Ok(Value::String(raw.to_string()))
                } else {
                    Err(trf!("Expected: {}", "应为：{}", options.join(", ")))
                }
            }
            Self::Path => {
                if raw.is_empty() {
                    Err(trf!("Expected: a path", "应为：路径"))
                } else {
                    Ok(Value::String(raw.to_string()))
                }
            }
        }
    }

    /// 读文件时的宽松解析：类型不对、取值不在候选里都算读不懂。
    pub(crate) fn read(&self, stored: &Value) -> Result<Value, String> {
        match (self, stored) {
            (Self::Options { options, .. }, Value::String(text))
                if options.contains(&text.as_str()) =>
            {
                Ok(Value::String(text.clone()))
            }
            (Self::Options { options, .. }, _) => {
                Err(trf!("Expected: {}", "应为：{}", options.join(", ")))
            }
            (Self::Path, Value::String(text)) if !text.is_empty() => {
                Ok(Value::String(text.clone()))
            }
            (Self::Path, _) => Err(trf!("Expected: a path", "应为：路径")),
        }
    }

    pub(crate) fn render(&self, value: &Value) -> String {
        match value {
            Value::Null => "none".to_string(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    /// 默认值的规范化 JSON；注册表里写坏了只会在测试里炸。
    pub(crate) fn default_value(&self) -> Value {
        match self {
            Self::Options { default, .. } => self
                .parse(default)
                .unwrap_or_else(|_| panic!("registered default {:?} does not parse", default)),
            Self::Path => Value::String(String::new()),
        }
    }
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
    fn a_leaf_field_hint_names_the_full_field_path() {
        let error = resolve("net.github.extra").unwrap_err();
        assert!(
            error.contains("Hint: \"net.github\" has no settings below it"),
            "{error}"
        );
    }

    #[test]
    fn rejects_malformed_paths() {
        for path in ["", "net.", ".net", "net..github"] {
            assert!(resolve(path).is_err(), "{path}");
        }
    }

    #[test]
    fn suggests_a_close_name() {
        let error = resolve("net.githb").unwrap_err();
        assert!(error.contains("did you mean net.github?"), "{error}");

        let error = resolve("banner").unwrap_err();
        assert!(error.contains("Available: alias, lang, net"), "{error}");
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
    fn enum_values_are_validated_and_rendered() {
        let leaf = match resolve("lang").unwrap() {
            Target::Leaf { leaf, .. } => leaf,
            other => panic!("expected leaf, got {other:?}"),
        };
        for raw in ["auto", "en", "zh"] {
            assert_eq!(leaf.parse(raw).unwrap(), Value::String(raw.to_string()));
            assert_eq!(
                leaf.read(&Value::String(raw.to_string())).unwrap(),
                Value::String(raw.to_string())
            );
        }
        assert!(leaf.parse("fr").is_err());
        assert!(leaf.parse("").is_err());
        assert!(leaf.read(&Value::String("fr".into())).is_err());
        assert!(leaf.read(&Value::Bool(true)).is_err());
        assert_eq!(leaf.render(&Value::String("zh".into())), "zh");
        assert_eq!(leaf.default_value(), Value::String("auto".into()));
    }

    #[test]
    fn static_leaves_are_found_by_path() {
        assert!(static_leaf("net.github").is_some());
        assert!(static_leaf("lang").is_some());
        assert!(static_leaf("alias.base").is_some());
        assert!(static_leaf("net").is_none());
        assert!(static_leaf("domains").is_none());
    }

    #[test]
    fn path_leaves_accept_any_non_empty_string() {
        let leaf = match resolve("alias.base").unwrap() {
            Target::Leaf { leaf, .. } => leaf,
            other => panic!("expected leaf, got {other:?}"),
        };
        assert_eq!(
            leaf.parse("/tmp/aliases").unwrap(),
            Value::String("/tmp/aliases".into())
        );
        assert!(leaf.parse("").is_err());
        assert!(leaf.read(&Value::String("/tmp/aliases".into())).is_ok());
        assert!(leaf.read(&Value::String(String::new())).is_err());
        assert!(leaf.read(&Value::Bool(true)).is_err());
        assert_eq!(
            leaf.render(&Value::String("/tmp/aliases".into())),
            "/tmp/aliases"
        );
    }
}
