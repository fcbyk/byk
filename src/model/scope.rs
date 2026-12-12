//! 一次解析的结果：`@` 左边是哪个域。
//!
//! 用户与文档叫它「域」（domain），代码沿用 `Scope`——`Domain` 已经是注册表里
//! 那条目录记录，两者不是一回事。
//!
//! 名字到根目录的映射在 [`crate::model::Domains`]；`work` 是结构性的内置域，
//! 其余由注册表提供，名字可以随时改。`config` / `shell` 不是域，是 `-c file` 的目标。

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// 当前工作目录
    Work,
    /// 命名域，如默认域 `alias`
    Named(String),
}

impl Scope {
    pub(crate) fn name(&self) -> &str {
        match self {
            Scope::Work => "work",
            Scope::Named(name) => name,
        }
    }

    /// 完整写法，用于拼 key 与提示文案。
    pub(crate) fn token(&self) -> String {
        format!("{}@", self.name())
    }

    /// 面向 `print` 的 JSON 与裸值的小写名。
    pub(crate) fn as_str(&self) -> &str {
        self.name()
    }
}
