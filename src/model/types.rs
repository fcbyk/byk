//! 别名文件的结构化数据类型。
//!
//! 扫描、合并、解析与执行共用这些类型。

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;

/// 执行方式，三态互斥。
///
/// 交互要求说话（模板 / 占位符提示 / Enter 确认），静默要求闭嘴，两者天然互斥。
/// 做成一个属性而不是两个布尔，是为了让「交互 + 静默」这种无意义组合不可表达，
/// 也避免「文件级交互 + 别名级静默」时用户还得额外写一个 false 才能生效。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// 普通：打印 byk 自己的提示行，然后直接执行
    #[default]
    Normal,
    /// 交互：逐项提示占位符，确认后执行（照常打印提示行）
    Interactive,
    /// 静默：不打印 byk 自己的提示行，stdout 只剩子进程输出
    Silent,
}

impl Mode {
    /// 从 JSON 值解析：只认 `"normal"` / `"interactive"` / `"silent"`，
    /// 其余一律回落 `Normal`。非法值由扫描阶段另行告警，这里保持完备——
    /// 免得一个拼写错误把整个别名从命名空间里弄消失。
    pub fn from_json(raw: &serde_json::Value) -> Mode {
        match raw.as_str() {
            Some("interactive") => Mode::Interactive,
            Some("silent") => Mode::Silent,
            _ => Mode::Normal,
        }
    }

    /// 序列化用的名字，与配置文件里写的一致。
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Normal => "normal",
            Mode::Interactive => "interactive",
            Mode::Silent => "silent",
        }
    }
}

impl<'de> Deserialize<'de> for Mode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        Ok(Mode::from_json(&raw))
    }
}

/// 命令数组的解析方式编号：`0` 纯拼接字符串（默认），`1` 直接执行，
/// `2` 从文件根顺序执行别名，`3` 相对当前分组顺序执行别名。
///
/// `3` 在扫描期展开成完整的 `2` 路径列表，执行层只认 `2`；未知编号在校验阶段报错并忽略别名。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandMode {
    /// 纯拼接字符串：按一个空格拼成 shell 命令，数组不写编号时也是它
    Join,
    /// 直接执行：不经过 shell，逐项作为 argv
    Exec,
    /// 顺序执行：按顺序启动本文件内的其他别名，每个目标一个 byk 子进程
    Sequence,
    /// 相对当前分组顺序执行：路径以当前别名所在分组为基准，扫描期展开成 `Sequence`
    RelativeSequence,
}

impl CommandMode {
    pub const JOIN_TAG: i64 = 0;
    pub const EXEC_TAG: i64 = 1;
    pub const SEQUENCE_TAG: i64 = 2;
    pub const RELATIVE_SEQUENCE_TAG: i64 = 3;

    pub fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            Self::JOIN_TAG => Some(Self::Join),
            Self::EXEC_TAG => Some(Self::Exec),
            Self::SEQUENCE_TAG => Some(Self::Sequence),
            Self::RELATIVE_SEQUENCE_TAG => Some(Self::RelativeSequence),
            _ => None,
        }
    }
}

/// `--desc` 的取值：一段通用描述，或按界面语言分开的 `{ "zh": ..., "en": ... }`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Description {
    /// 字符串写法：所有界面语言共用。
    Plain(String),
    /// 对象写法：`zh` / `en` 各给一段，缺一种时回落到另一种。
    Localized {
        zh: Option<String>,
        en: Option<String>,
    },
}

impl Description {
    /// 从 JSON 值解析；字符串或含 `zh` / `en` 字符串字段的对象之外一律 `None`。
    pub fn from_json(raw: &serde_json::Value) -> Option<Self> {
        if let Some(text) = raw.as_str() {
            return Some(Self::Plain(text.to_string()));
        }
        let object = raw.as_object()?;
        let zh = object
            .get("zh")
            .and_then(|value| value.as_str())
            .map(str::to_string);
        let en = object
            .get("en")
            .and_then(|value| value.as_str())
            .map(str::to_string);
        if zh.is_none() && en.is_none() {
            return None;
        }
        Some(Self::Localized { zh, en })
    }

    /// 当前界面语言下的文本；缺这一语言时回落到另一种，两种都没有才返回 `None`。
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Plain(text) => Some(text),
            Self::Localized { zh, en } => match crate::i18n::current() {
                crate::i18n::Lang::Zh => zh.as_deref().or(en.as_deref()),
                crate::i18n::Lang::En => en.as_deref().or(zh.as_deref()),
            },
        }
    }
}

/// 别名命令：交给 shell 解析的文本、不经 shell 直接执行的 argv，或本文件内的顺序别名列表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// shell 文本（`sh -c` / `cmd /C`）
    Shell(String),
    /// 直接执行：`argv[0]` 是程序，其余是参数
    Exec(Vec<String>),
    /// 顺序执行：本文件内的别名路径列表，每项启动一个 byk 子进程
    Sequence(Vec<String>),
}

impl From<&str> for Command {
    fn from(value: &str) -> Self {
        Command::Shell(value.to_string())
    }
}

impl From<String> for Command {
    fn from(value: String) -> Self {
        Command::Shell(value)
    }
}

/// `--cmd` 接受字符串，或带解析方式编号的命令数组。
///
/// 编号 0 与不写编号（全字符串数组）都按一个空格拼成 shell 文本；编号 1 直接执行 argv；
/// 编号 2 顺序执行本文件内的其他别名；编号 3 由扫描期展开为编号 2，不在这里解析。
impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        match raw {
            serde_json::Value::String(command) => Ok(Command::Shell(command)),
            serde_json::Value::Array(items) => parse_command_array(&items).ok_or_else(|| {
                serde::de::Error::custom(
                    "--cmd array must be strings, [0, strings...], [1, program, args...], or [2, alias...]",
                )
            }),
            _ => Err(serde::de::Error::custom(
                "--cmd must be a string or an array",
            )),
        }
    }
}

fn parse_command_array(items: &[serde_json::Value]) -> Option<Command> {
    let first = items.first()?;
    if first.is_number() {
        let rest = &items[1..];
        let strings: Vec<String> = rest
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()?;
        return match CommandMode::from_tag(first.as_i64()?) {
            Some(CommandMode::Exec) if !strings.is_empty() && !strings[0].is_empty() => {
                Some(Command::Exec(strings))
            }
            Some(CommandMode::Join) if !strings.is_empty() => {
                Some(Command::Shell(strings.join(" ")))
            }
            Some(CommandMode::Sequence)
                if !strings.is_empty() && strings.iter().all(|path| !path.is_empty()) =>
            {
                Some(Command::Sequence(strings))
            }
            _ => None,
        };
    }
    let strings: Vec<&str> = items
        .iter()
        .map(serde_json::Value::as_str)
        .collect::<Option<_>>()?;
    if strings.is_empty() {
        None
    } else {
        Some(Command::Shell(strings.join(" ")))
    }
}

/// 别名值类型（叶子节点）。
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum AliasValue {
    Str(String),
    /// 直接执行数组：`[1, program, args...]`
    Exec(Vec<String>),
    /// 顺序执行数组：`[2, alias.path, ...]`
    Sequence(Vec<String>),
    /// 对象格式：{ "--cmd": "...", "--cwd": "...", "--mode": "silent", "--desc": "...", "--recursive": true }
    Meta {
        #[serde(rename = "--cmd")]
        cmd: Command,
        #[serde(rename = "--cwd")]
        #[serde(default)]
        cwd: Option<String>,
        #[serde(rename = "--mode")]
        #[serde(default)]
        mode: Option<Mode>,
        #[serde(rename = "--desc")]
        #[serde(default, deserialize_with = "deserialize_description")]
        description: Option<Description>,
        /// 允许该别名在调用链上重复进入，用于刻意自调用（如 `FOO=1 byk build`）
        #[serde(rename = "--recursive")]
        #[serde(default, deserialize_with = "deserialize_recursive")]
        recursive: Option<bool>,
    },
}

/// `--desc` 的解析：字符串或 `{ "zh": ..., "en": ... }`；其他形状让整条别名不成立，
/// 与校验层给出的「已忽略该别名」保持一致。
fn deserialize_description<'de, D>(deserializer: D) -> Result<Option<Description>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = serde_json::Value::deserialize(deserializer)?;
    Description::from_json(&raw)
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("--desc must be a string or a { zh, en } object"))
}

/// `--recursive` 的宽容解析：布尔为准，`"true"` / `1` 之类也认，其余按假处理。
///
/// 与 `--mode` 同一套思路——字段写错不该让整条别名从命名空间里静默消失，
/// 那比把 `--recursive` 当成 `false` 难查得多。
fn deserialize_recursive<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = serde_json::Value::deserialize(deserializer)?;
    Ok(Some(match raw {
        serde_json::Value::Bool(b) => b,
        serde_json::Value::String(s) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        _ => false,
    }))
}

#[derive(Debug, Clone)]
pub struct AliasDefinition {
    pub command: Command,
    pub cwd: Option<String>,
    /// 执行方式，默认 `Mode::Normal`
    pub mode: Mode,
    pub description: Option<Description>,
    /// 是否放行调用链上的重复进入（`--recursive`）
    pub recursive: bool,
}

/// 把叶子值转换成可执行定义。
pub fn to_alias_definition(value: &AliasValue) -> AliasDefinition {
    match value {
        AliasValue::Str(command) => AliasDefinition {
            command: Command::Shell(command.clone()),
            cwd: None,
            mode: Mode::Normal,
            description: None,
            recursive: false,
        },
        AliasValue::Exec(argv) => AliasDefinition {
            command: Command::Exec(argv.clone()),
            cwd: None,
            mode: Mode::Normal,
            description: None,
            recursive: false,
        },
        AliasValue::Sequence(paths) => AliasDefinition {
            command: Command::Sequence(paths.clone()),
            cwd: None,
            mode: Mode::Normal,
            description: None,
            recursive: false,
        },
        AliasValue::Meta {
            cmd,
            cwd,
            mode,
            description,
            recursive,
        } => AliasDefinition {
            command: cmd.clone(),
            cwd: cwd.clone(),
            mode: mode.unwrap_or(Mode::Normal),
            description: description.clone(),
            recursive: recursive.unwrap_or(false),
        },
    }
}

/// 单个别名文件的数据结构。
#[derive(Debug, Clone)]
pub struct AliasFile {
    /// 展示与诊断标签：`<来源标签>@<stem>`（如 `alias@release`），不用于定位路径。
    pub label: String,
    /// 同一份内容被多个来源扫到时是否优先保留本文件（`work` 优先）。
    pub prefer_on_duplicate: bool,
    /// 过滤后的原始 JSON（已去除 --cwd/--mode/--private/--clone/--paths/--var，已过滤非法 key）
    pub aliases: serde_json::Map<String, serde_json::Value>,
    pub path: PathBuf,
    /// 文件级 --cwd，所有子别名自动继承（除非自行指定）
    pub inherited_cwd: Option<String>,
    /// 文件级 --mode，所有子别名自动继承（除非自行指定）
    pub inherited_mode: Option<Mode>,
    /// 文件级 --private：为真时不进入合并空间，只能通过 `alias.run work@file key` 调用
    pub inherited_private: bool,
    /// 文件级 --paths，需要前置到 PATH 环境变量的目录列表
    pub inherited_paths: Vec<String>,
}

/// 合并后叶子节点，包含来源信息。
#[derive(Debug, Clone)]
pub struct ResolvedAlias {
    pub definition: AliasDefinition,
    /// 来源文件 key，如 "work@release"
    pub source: String,
    /// 来源配置文件路径（文件本身，非目录）
    pub source_path: Option<PathBuf>,
    /// 解析后生效的 `--paths`（文件 / 分组 / 别名逐层覆盖的结果），需要前置到 PATH 环境变量
    pub paths: Vec<String>,
}

/// 合并配置树节点：叶子（`alias`）与分组（`children`）互斥。
#[derive(Debug, Clone, Default)]
pub struct MergedNode {
    pub alias: Option<ResolvedAlias>,
    pub children: HashMap<String, MergedNode>,
    /// 分组级 `--desc`：只描述本组，不继承给子别名；被多个文件贡献时丢弃。
    pub description: Option<Description>,
    /// 贡献过这个节点的文件 key。多个来源时说明分组发生了合并。
    pub sources: Vec<String>,
    /// 该路径冲突：叶子被重复定义，或叶子与分组并存。
    pub conflicted: bool,
}

pub type MergedConfig = HashMap<String, MergedNode>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, set};
    use serde_json::json;

    #[test]
    fn description_plain_is_shared_by_every_language() {
        let description = Description::from_json(&json!("Build the app")).unwrap();
        set(Lang::Zh);
        assert_eq!(description.text(), Some("Build the app"));
        set(Lang::En);
        assert_eq!(description.text(), Some("Build the app"));
    }

    #[test]
    fn description_object_follows_the_current_language() {
        let description =
            Description::from_json(&json!({"zh": "构建应用", "en": "Build the app"})).unwrap();
        set(Lang::Zh);
        assert_eq!(description.text(), Some("构建应用"));
        set(Lang::En);
        assert_eq!(description.text(), Some("Build the app"));
    }

    #[test]
    fn description_object_falls_back_to_the_other_language() {
        let description = Description::from_json(&json!({"zh": "仅中文"})).unwrap();
        set(Lang::En);
        assert_eq!(description.text(), Some("仅中文"));
    }

    #[test]
    fn description_rejects_other_shapes() {
        assert!(Description::from_json(&json!(42)).is_none());
        assert!(Description::from_json(&json!({})).is_none());
        assert!(Description::from_json(&json!({"zh": 42})).is_none());
        assert!(Description::from_json(&json!({"fr": "bonjour"})).is_none());
    }

    #[test]
    fn meta_accepts_a_localized_description() {
        let value: AliasValue = serde_json::from_value(json!({
            "--cmd": "make",
            "--desc": {"zh": "构建", "en": "Build"}
        }))
        .unwrap();
        let definition = to_alias_definition(&value);
        set(Lang::Zh);
        assert_eq!(
            definition.description.as_ref().and_then(Description::text),
            Some("构建")
        );
        set(Lang::En);
    }

    #[test]
    fn meta_with_an_invalid_description_is_rejected() {
        assert!(
            serde_json::from_value::<AliasValue>(json!({"--cmd": "make", "--desc": 42})).is_err()
        );
    }

    #[test]
    fn command_arrays_use_mode_tags_and_default_to_join() {
        let parse = |value: serde_json::Value| serde_json::from_value::<Command>(value);
        assert_eq!(
            parse(json!("echo hi")).unwrap(),
            Command::Shell("echo hi".into())
        );
        assert_eq!(
            parse(json!(["echo", "hi"])).unwrap(),
            Command::Shell("echo hi".into())
        );
        assert_eq!(
            parse(json!([0, "echo", "hi"])).unwrap(),
            Command::Shell("echo hi".into())
        );
        assert_eq!(
            parse(json!([1, "echo", "hi"])).unwrap(),
            Command::Exec(vec!["echo".into(), "hi".into()])
        );
        assert_eq!(
            parse(json!([2, "dev.lint", "dev.test"])).unwrap(),
            Command::Sequence(vec!["dev.lint".into(), "dev.test".into()])
        );
        for bad in [
            json!([]),
            json!([0]),
            json!([1]),
            json!([1, ""]),
            json!([2]),
            json!([2, ""]),
            json!([2, "dev.lint", 1]),
            // 编号 3 在扫描期展开成编号 2，Command 本身不接受未展开的相对路径
            json!([3, "echo"]),
            json!(["echo", 1]),
            json!([0, "echo", 1]),
            json!([1, "echo", 1]),
        ] {
            assert!(parse(bad).is_err());
        }
    }
}
