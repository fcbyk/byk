//! 别名文件的结构化数据类型。
//!
//! 扫描、合并、解析与执行共用这些类型。

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::scope::Scope;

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

/// 别名命令：交给 shell 解析的文本，或不经 shell 直接执行的 argv。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// shell 文本（`sh -c` / `cmd /C`）
    Shell(String),
    /// 直接执行：`argv[0]` 是程序，其余是参数
    Exec(Vec<String>),
}

impl Command {
    /// 展示与兼容用的单行文本：shell 原样返回，argv 按当前平台规则引用后拼接。
    pub fn render(&self) -> String {
        match self {
            Command::Shell(command) => command.clone(),
            Command::Exec(argv) => crate::utils::quote::join(argv),
        }
    }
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

/// `--cmd` 只接受字符串，或以数字 0 开头的 argv 数组。
impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        match raw {
            serde_json::Value::String(command) => Ok(Command::Shell(command)),
            serde_json::Value::Array(items) => {
                let mut iter = items.iter();
                let is_mode_zero = iter.next().and_then(serde_json::Value::as_i64) == Some(0);
                let argv: Option<Vec<String>> =
                    iter.map(|item| item.as_str().map(str::to_string)).collect();
                match argv {
                    Some(argv) if is_mode_zero && !argv.is_empty() && !argv[0].is_empty() => {
                        Ok(Command::Exec(argv))
                    }
                    _ => Err(serde::de::Error::custom(
                        "--cmd array must be strings or start with mode 0",
                    )),
                }
            }
            _ => Err(serde::de::Error::custom(
                "--cmd must be a string or an array",
            )),
        }
    }
}

/// 别名值类型（叶子节点）。
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum AliasValue {
    Str(String),
    /// 直接执行数组：`[0, program, args...]`
    Exec(Vec<String>),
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
    /// 文件 key: "work@release" | "alias@release" | "work@" | "alias@"
    pub key: String,
    pub scope: Scope,
    /// 过滤后的原始 JSON（已去除 --cwd/--mode/--private/--clone/--paths/--var，已过滤非法 key）
    pub aliases: serde_json::Map<String, serde_json::Value>,
    pub path: PathBuf,
    /// 文件级 --cwd，所有子别名自动继承（除非自行指定）
    pub inherited_cwd: Option<String>,
    /// 文件级 --mode，所有子别名自动继承（除非自行指定）
    pub inherited_mode: Option<Mode>,
    /// 文件级 --private：为真时不进入合并空间，只能通过 `--scope work@file key` 调用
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
}
