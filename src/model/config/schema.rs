//! 设置项的地址树：键名、取值类型、默认值与说明。
//!
//! 地址是点号分隔的路径，`net.github` 与 `domains.proj.path` 一样对待。`domains` 是唯一的
//! Map 节点：中间那段是域名（运行时才知道），最后一段是固定字段。

use serde_json::Value;

use std::path::PathBuf;

use super::super::domain::{DEFAULT_DOMAIN, Domains, validate_domain_name};

/// 一个叶子设置项。
#[derive(Debug)]
pub(crate) struct Leaf {
    pub(crate) kind: Kind,
    pub(crate) default: &'static str,
    pub(crate) description: &'static str,
}

/// Map 节点里的一项固定字段。
#[derive(Debug)]
pub(crate) struct Field {
    pub(crate) name: &'static str,
    pub(crate) kind: Kind,
    pub(crate) description: &'static str,
}

/// 地址树上的一层。
#[derive(Debug)]
pub(crate) enum Node {
    Leaf(Leaf),
    Group {
        description: &'static str,
        children: &'static [(&'static str, Node)],
    },
    Map {
        description: &'static str,
        fields: &'static [Field],
    },
}

/// 取值范围。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Enum(&'static [&'static str]),
    Bool,
    Path,
    /// `<user>/<repo>`：一个 tap 仓库，两段都是 GitHub 上合法的名字；空串表示没有。
    Repo,
}

/// `<user>/<repo>` 的形态：两段，各自是合法的 GitHub 用户名 / 仓库名。
///
/// 与 `byk file tap` 解析仓库时的规则一致——那里管命令行输入，这里管设置文件，
/// 两边都不该放进一个拼不成目录的名字。
fn split_repo(value: &str) -> Option<(&str, &str)> {
    let (user, repo) = value.split_once('/')?;
    if repo.contains('/') {
        return None;
    }

    let user_ok = (1..=39).contains(&user.len())
        && !user.starts_with('-')
        && !user.ends_with('-')
        && user
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    let repo_ok = (1..=100).contains(&repo.len())
        && repo != "."
        && repo != ".."
        && repo
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));

    (user_ok && repo_ok).then_some((user, repo))
}

/// `domains.<名字>.*` 的字段表。
pub(crate) const DOMAIN_FIELDS: &[Field] = &[
    Field {
        name: "path",
        kind: Kind::Path,
        description: "Root directory; must already exist",
    },
    Field {
        name: "merge",
        kind: Kind::Bool,
        description: "Join bare lookups",
    },
];

/// 整棵地址树。
pub(crate) const ROOT: Node = Node::Group {
    description: "byk settings",
    children: &[
        (
            "command",
            Node::Group {
                description: "Built-in commands that stay off until enabled",
                children: &[
                    (
                        "add",
                        Node::Leaf(Leaf {
                            kind: Kind::Bool,
                            default: "false",
                            description: "Install one alias file from a tap index or a script",
                        }),
                    ),
                    (
                        "remove",
                        Node::Leaf(Leaf {
                            kind: Kind::Bool,
                            default: "false",
                            description: "Delete what `add` installed",
                        }),
                    ),
                ],
            },
        ),
        (
            "net",
            Node::Group {
                description: "How byk reaches the network",
                children: &[(
                    "github",
                    Node::Leaf(Leaf {
                        kind: Kind::Enum(&["direct", "ghproxy"]),
                        default: "direct",
                        description: "How byk reaches GitHub files (gh-proxy is a mirror in mainland China)",
                    }),
                )],
            },
        ),
        (
            "tap",
            Node::Group {
                description: "Tap repositories",
                children: &[(
                    "default",
                    Node::Leaf(Leaf {
                        kind: Kind::Repo,
                        default: "",
                        description: "Repository a single-key --tap lookup asks first; none when unset",
                    }),
                )],
            },
        ),
        (
            "domains",
            Node::Map {
                description: "Extra file domains",
                fields: DOMAIN_FIELDS,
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
        description: &'static str,
        children: &'static [(&'static str, Node)],
    },
    Map {
        segments: Vec<String>,
        description: &'static str,
    },
    Entry {
        segments: Vec<String>,
        name: String,
    },
    Field {
        segments: Vec<String>,
        name: String,
        field: &'static Field,
    },
}

impl Target {
    pub(crate) fn segments(&self) -> &[String] {
        match self {
            Self::Leaf { segments, .. }
            | Self::Group { segments, .. }
            | Self::Map { segments, .. }
            | Self::Entry { segments, .. }
            | Self::Field { segments, .. } => segments,
        }
    }

    /// 规范化后的完整地址。
    pub(crate) fn path(&self) -> String {
        self.segments().join(".")
    }

    pub(crate) fn field(&self) -> Option<&'static Field> {
        match self {
            Self::Field { field, .. } => Some(field),
            _ => None,
        }
    }
}

/// 调用方允许这次寻址做什么；域名是否存在、能否新建都取决于它。
pub(crate) enum Intent {
    /// `get`：域名必须已经登记。
    Read,
    /// `set`：`create` 为真时允许登记新域。
    Write { create: bool },
}

/// 按点号路径解析；域名是否合法/存在由 [`Intent`] 决定。
pub(crate) fn resolve(path: &str, domains: &Domains, intent: Intent) -> Result<Target, String> {
    let (target, domain) = walk(path)?;
    let Some(name) = domain else {
        return Ok(target);
    };

    let registered = domains.get(&name).is_some() || name == DEFAULT_DOMAIN;
    match intent {
        Intent::Read if !registered => {
            return Err(format!(
                "Unknown domain: {name:?}\nHint: `byk file config list` shows what is registered"
            ));
        }
        Intent::Write { create: false } if !registered => {
            return Err(format!(
                "Unknown domain: {name:?}\nHint: pass --new to register it"
            ));
        }
        Intent::Write { create: true } if registered => {
            return Err(format!(
                "Domain {name:?} is already registered\nHint: drop --new to change it"
            ));
        }
        _ => {}
    }
    Ok(target)
}

/// 只做结构解析：不查域名登记，只看树。
fn walk(path: &str) -> Result<(Target, Option<String>), String> {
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
                    return Ok((
                        Target::Group {
                            segments: seen,
                            description,
                            children,
                        },
                        None,
                    ));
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
                    return Err(format!(
                        "Invalid setting: {:?}\nHint: {:?} has no settings below it",
                        path,
                        seen.join(".")
                    ));
                }
                return Ok((
                    Target::Leaf {
                        segments: seen,
                        leaf,
                    },
                    None,
                ));
            }
            Node::Map {
                description,
                fields,
                ..
            } => {
                if index == segments.len() {
                    return Ok((
                        Target::Map {
                            segments: seen,
                            description,
                        },
                        None,
                    ));
                }
                let name = segments[index];
                if !validate_domain_name(name) {
                    return Err(format!(
                        "Invalid domain name: {name:?}\nHint: a lowercase letter first, then letters, digits, `-` or `_`"
                    ));
                }
                if name == "work" {
                    return Err(format!(
                        "Domain name {name:?} is reserved\nHint: `work@` is built in"
                    ));
                }
                seen.push(name.to_string());
                index += 1;
                if index == segments.len() {
                    return Ok((
                        Target::Entry {
                            segments: seen,
                            name: name.to_string(),
                        },
                        Some(name.to_string()),
                    ));
                }

                let Some(field) = fields.iter().find(|field| field.name == segments[index]) else {
                    return Err(unknown(
                        &seen,
                        segments[index],
                        fields.iter().map(|field| field.name),
                    ));
                };
                seen.push(field.name.to_string());
                index += 1;
                if index != segments.len() {
                    return Err(format!(
                        "Invalid setting: {path:?}\nHint: {:?} has no settings below it",
                        field.name
                    ));
                }
                return Ok((
                    Target::Field {
                        segments: seen,
                        name: name.to_string(),
                        field,
                    },
                    Some(name.to_string()),
                ));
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

/// 某个静态叶子（不含 `domains`）：`net.github` 这类。
pub(crate) fn static_leaf(path: &str) -> Option<&'static Leaf> {
    match walk(path).ok()?.0 {
        Target::Leaf { leaf, .. } => Some(leaf),
        _ => None,
    }
}

/// 路径的补全候选。`partial` 是光标前的整词，可能是 `net.g` 或 `domains.proj.`。
pub(crate) fn candidates(partial: &str, domains: &Domains) -> Vec<String> {
    let (prefix, typed) = match partial.rfind('.') {
        Some(index) => (&partial[..=index], &partial[index + 1..]),
        None => ("", partial),
    };

    let bare = prefix.strip_suffix('.').unwrap_or(prefix);
    let target = if bare.is_empty() {
        root()
    } else {
        walk(bare).ok().map(|(target, _)| target)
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
        Target::Map { .. } => domains
            .names()
            .filter(|name| name.starts_with(typed))
            .map(|name| format!("{prefix}{name}."))
            .collect(),
        Target::Entry { .. } => DOMAIN_FIELDS
            .iter()
            .filter(|field| field.name.starts_with(typed))
            .map(|field| format!("{prefix}{}", field.name))
            .collect(),
        _ => Vec::new(),
    }
}

/// 某个地址的取值候选：枚举给全部可选值，布尔给真假，其余没有候选。
pub(crate) fn value_candidates(path: &str, partial: &str) -> Vec<String> {
    let Ok((target, _)) = walk(path) else {
        return Vec::new();
    };
    let kind = match target {
        Target::Leaf { leaf, .. } => leaf.kind,
        Target::Field { field, .. } => field.kind,
        _ => return Vec::new(),
    };
    kind.choices()
        .iter()
        .filter(|choice| choice.starts_with(partial))
        .map(|choice| (*choice).to_string())
        .collect()
}

/// 补全界面上的说明：组、Map、叶子各不相同。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    let dotted = candidate.strip_suffix('.').unwrap_or(candidate);
    if dotted.is_empty() {
        return None;
    }
    match walk(dotted).ok()?.0 {
        Target::Leaf { leaf, .. } => Some(leaf.description),
        Target::Field { field, .. } => Some(field.description),
        Target::Group { description, .. } => Some(description),
        Target::Map { description, .. } => Some(description),
        Target::Entry { .. } => Some("A file domain"),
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
            description,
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
    let mut message = format!("Unknown setting: {:?}", format!("{prefix}{typed}"));
    match nearest(typed, &names) {
        Some(close) => message.push_str(&format!("\nHint: did you mean {prefix}{close}?")),
        None if !names.is_empty() => {
            message.push_str(&format!("\nAvailable: {}", names.join(", ")));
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

/// `~` 展开。`utils` 是独立的叶子模块，model 用不到它，这里留一份最小的。
fn expand_home(raw: &str) -> PathBuf {
    match raw.strip_prefix('~') {
        Some(rest) => {
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        None => PathBuf::from(raw),
    }
}

fn invalid(path: &str) -> String {
    format!(
        "Invalid setting: {path:?}\nHint: use a dotted path, e.g. `net.github` or `domains.proj.path`"
    )
}

fn repo_expected() -> String {
    "Expected: <user>/<repo>, e.g. fcbyk/tap".to_string()
}

impl Kind {
    pub(crate) fn choices(self) -> &'static [&'static str] {
        match self {
            Self::Enum(values) => values,
            Self::Bool => &["true", "false"],
            Self::Path | Self::Repo => &[],
        }
    }

    /// 写入时的校验与规范化；错误只带“期望什么”，由调用方补上键名。
    pub(crate) fn parse(self, raw: &str) -> Result<Value, String> {
        match self {
            Self::Enum(values) if values.contains(&raw) => Ok(Value::String(raw.to_string())),
            Self::Enum(values) => Err(format!("Expected: {}", values.join(", "))),
            Self::Bool => match raw.to_ascii_lowercase().as_str() {
                "true" | "yes" | "on" | "1" => Ok(Value::Bool(true)),
                "false" | "no" | "off" | "0" => Ok(Value::Bool(false)),
                _ => Err("Expected: true, false".to_string()),
            },
            Self::Path => {
                let path = expand_home(raw);
                if raw.is_empty() || !path.is_absolute() {
                    return Err("Expected: an absolute path or `~/...`".to_string());
                }
                Ok(Value::String(path.to_string_lossy().into_owned()))
            }
            // 空串是「没有默认仓库」，与 `unset` 同一个结果；默认值也写成空串
            Self::Repo if raw.is_empty() => Ok(Value::Null),
            Self::Repo => match split_repo(raw) {
                Some((user, repo)) => Ok(Value::String(format!("{user}/{repo}"))),
                None => Err(repo_expected()),
            },
        }
    }

    /// 读文件时的宽松解析：类型不对、取值不在候选里都算读不懂。
    pub(crate) fn read(self, stored: &Value) -> Result<Value, String> {
        match self {
            Self::Enum(values) => match stored {
                Value::String(text) if values.contains(&text.as_str()) => {
                    Ok(Value::String(text.clone()))
                }
                _ => Err(format!("Expected: {}", values.join(", "))),
            },
            Self::Bool => match stored {
                Value::Bool(value) => Ok(Value::Bool(*value)),
                Value::String(text) => self.parse(text),
                _ => Err("Expected: true, false".to_string()),
            },
            Self::Path => match stored {
                Value::String(text) if !text.is_empty() => Ok(Value::String(text.clone())),
                _ => Err("Expected: an absolute path".to_string()),
            },
            Self::Repo => match stored {
                Value::Null => Ok(Value::Null),
                Value::String(text) if text.is_empty() => Ok(Value::Null),
                Value::String(text) if split_repo(text).is_some() => {
                    Ok(Value::String(text.clone()))
                }
                _ => Err(repo_expected()),
            },
        }
    }

    pub(crate) fn render(self, value: &Value) -> String {
        match value {
            Value::Null => "none".to_string(),
            Value::String(text) => text.clone(),
            Value::Bool(true) => "true".to_string(),
            Value::Bool(false) => "false".to_string(),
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
    use super::super::super::DEFAULT_DOMAIN;
    use super::*;

    fn domains() -> Domains {
        Domains::with_default(DEFAULT_DOMAIN, PathBuf::from("/home/u/.byk/alias"))
    }

    fn with_proj() -> Domains {
        let mut domains = domains();
        domains.insert("proj", PathBuf::from("/work/proj"), false);
        domains
    }

    #[test]
    fn resolves_top_level_leaves() {
        let target = resolve("net.github", &domains(), Intent::Read).unwrap();
        assert_eq!(target.path(), "net.github");
        assert!(matches!(target, Target::Leaf { .. }));
    }

    #[test]
    fn group_alone_is_a_target_but_not_a_value() {
        let target = resolve("net", &domains(), Intent::Read).unwrap();
        assert!(matches!(target, Target::Group { .. }));
    }

    #[test]
    fn domains_has_three_levels() {
        let map = resolve("domains", &domains(), Intent::Read).unwrap();
        assert_eq!(map.path(), "domains");

        let entry = resolve("domains.proj", &with_proj(), Intent::Read).unwrap();
        assert_eq!(entry.path(), "domains.proj");

        let field = resolve("domains.proj.merge", &with_proj(), Intent::Read).unwrap();
        assert_eq!(field.path(), "domains.proj.merge");
        assert_eq!(field.field().map(|field| field.name), Some("merge"));
    }

    #[test]
    fn unknown_domains_depend_on_the_intent() {
        let error = resolve("domains.proj.path", &domains(), Intent::Read).unwrap_err();
        assert!(error.contains("Unknown domain"), "{error}");

        let error = resolve(
            "domains.proj.path",
            &domains(),
            Intent::Write { create: false },
        )
        .unwrap_err();
        assert!(error.contains("--new"), "{error}");

        assert!(
            resolve(
                "domains.proj.path",
                &domains(),
                Intent::Write { create: true }
            )
            .is_ok()
        );
        assert!(resolve("domains.proj.path", &with_proj(), Intent::Read).is_ok());

        let error = resolve(
            "domains.proj.path",
            &with_proj(),
            Intent::Write { create: true },
        )
        .unwrap_err();
        assert!(error.contains("already registered"), "{error}");
    }

    #[test]
    fn the_default_domain_is_always_registered() {
        assert!(resolve("domains.alias.path", &domains(), Intent::Read).is_ok());
    }

    #[test]
    fn rejects_bad_names_and_malformed_paths() {
        let error = resolve(
            "domains.Proj.path",
            &domains(),
            Intent::Write { create: true },
        )
        .unwrap_err();
        assert!(error.contains("Invalid domain name"), "{error}");

        let error = resolve(
            "domains.work.path",
            &domains(),
            Intent::Write { create: true },
        )
        .unwrap_err();
        assert!(error.contains("reserved"), "{error}");

        for path in ["", "net.", ".net", "net..github"] {
            assert!(resolve(path, &domains(), Intent::Read).is_err(), "{path}");
        }
    }

    #[test]
    fn suggests_a_close_name() {
        let error = resolve("net.githb", &domains(), Intent::Read).unwrap_err();
        assert!(error.contains("did you mean net.github?"), "{error}");

        let error = resolve("banner", &domains(), Intent::Read).unwrap_err();
        assert!(
            error.contains("Available: command, net, tap, domains"),
            "{error}"
        );
    }

    #[test]
    fn leaves_are_listed_in_registry_order() {
        let paths: Vec<String> = leaves().into_iter().map(|(path, _)| path).collect();
        assert_eq!(
            paths,
            vec!["command.add", "command.remove", "net.github", "tap.default"]
        );
    }

    #[test]
    fn completion_walks_the_tree() {
        assert_eq!(
            candidates("", &domains()),
            vec!["command.", "net.", "tap.", "domains."]
        );
        assert_eq!(candidates("net.", &domains()), vec!["net.github"]);
        assert_eq!(candidates("net.g", &domains()), vec!["net.github"]);
        assert!(candidates("net.github.", &domains()).is_empty());
        assert_eq!(candidates("tap.", &domains()), vec!["tap.default"]);
        assert_eq!(candidates("ta", &domains()), vec!["tap."]);
    }

    #[test]
    fn completion_offers_registered_domains_and_their_fields() {
        let domains = with_proj();
        assert_eq!(
            candidates("domains.", &domains),
            vec!["domains.alias.", "domains.proj."]
        );
        assert_eq!(candidates("domains.pr", &domains), vec!["domains.proj."]);
        assert_eq!(
            candidates("domains.proj.", &domains),
            vec!["domains.proj.path", "domains.proj.merge"]
        );
        assert_eq!(
            candidates("domains.proj.m", &domains),
            vec!["domains.proj.merge"]
        );
    }

    #[test]
    fn values_complete_only_for_choices() {
        assert_eq!(
            value_candidates("net.github", ""),
            vec!["direct", "ghproxy"]
        );
        assert_eq!(value_candidates("domains.proj.merge", "t"), vec!["true"]);
        assert!(value_candidates("domains.proj.path", "").is_empty());
    }

    #[test]
    fn describes_groups_maps_and_leaves() {
        assert_eq!(describe("net."), Some("How byk reaches the network"));
        assert_eq!(
            describe("net.github"),
            Some("How byk reaches GitHub files (gh-proxy is a mirror in mainland China)")
        );
        assert_eq!(describe("tap."), Some("Tap repositories"));
        assert_eq!(
            describe("tap.default"),
            Some("Repository a single-key --tap lookup asks first; none when unset")
        );
        assert_eq!(
            describe("command."),
            Some("Built-in commands that stay off until enabled")
        );
        assert_eq!(
            describe("command.add"),
            Some("Install one alias file from a tap index or a script")
        );
        assert_eq!(describe("domains."), Some("Extra file domains"));
        assert_eq!(
            describe("domains.proj.path"),
            Some("Root directory; must already exist")
        );
        assert_eq!(describe("nope"), None);
    }

    #[test]
    fn the_default_tap_repository_is_a_user_and_repo_pair() {
        let target = resolve("tap.default", &domains(), Intent::Read).unwrap();
        assert_eq!(target.path(), "tap.default");

        assert_eq!(
            Kind::Repo.parse("fcbyk/tap").unwrap(),
            Value::String("fcbyk/tap".to_string())
        );
        // GitHub 上的仓库名可以带 `byk-`；去掉前缀是 tap 层的事，这里只认形态
        assert_eq!(
            Kind::Repo.parse("fcbyk/byk-tap").unwrap(),
            Value::String("fcbyk/byk-tap".to_string())
        );
        assert_eq!(
            Kind::Repo.read(&serde_json::json!("fcbyk/tap")).unwrap(),
            Value::String("fcbyk/tap".to_string())
        );
    }

    #[test]
    fn rejects_values_that_are_not_a_repository() {
        // 空串是「没有默认仓库」，不是写得不好的仓库名
        assert_eq!(Kind::Repo.parse("").unwrap(), Value::Null);
        assert_eq!(Kind::Repo.default_value(""), Value::Null, "默认值就是空");
        assert_eq!(Kind::Repo.render(&Value::Null), "none");

        for bad in [
            "tap",
            "fcbyk/",
            "/tap",
            "fcbyk/tap/x",
            "-fcbyk/tap",
            "fc byk/tap",
            "fc.byk/tap",
            "fcbyk/ta p",
        ] {
            let error = Kind::Repo.parse(bad).unwrap_err();
            assert_eq!(error, "Expected: <user>/<repo>, e.g. fcbyk/tap", "{bad}");
        }

        assert!(Kind::Repo.read(&serde_json::json!(1)).is_err());
        assert_eq!(
            Kind::Repo.read(&serde_json::json!(null)).unwrap(),
            Value::Null
        );
        assert_eq!(
            Kind::Repo.read(&serde_json::json!("")).unwrap(),
            Value::Null
        );
    }

    #[test]
    fn bools_accept_the_usual_spellings_but_render_one() {
        for raw in ["true", "yes", "on", "1", "TRUE"] {
            assert_eq!(Kind::Bool.parse(raw).unwrap(), Value::Bool(true), "{raw}");
        }
        for raw in ["false", "no", "off", "0"] {
            assert_eq!(Kind::Bool.parse(raw).unwrap(), Value::Bool(false), "{raw}");
        }
        assert!(Kind::Bool.parse("maybe").is_err());
        assert_eq!(Kind::Bool.render(&Value::Bool(true)), "true");
    }

    #[test]
    fn paths_expand_the_tilde_and_require_an_absolute_form() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            Kind::Path.parse("~/work").unwrap(),
            Value::String(home.join("work").to_string_lossy().into_owned())
        );
        assert!(Kind::Path.parse("work").is_err());
        assert!(Kind::Path.parse("").is_err());
    }

    #[test]
    fn reads_are_lenient_about_json_types() {
        assert_eq!(
            Kind::Bool.read(&serde_json::json!("yes")).unwrap(),
            Value::Bool(true)
        );
        assert!(Kind::Bool.read(&serde_json::json!(5)).is_err());
        assert!(Kind::Enum(&["a"]).read(&serde_json::json!("b")).is_err());
    }
}
