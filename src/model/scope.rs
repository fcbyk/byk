//! 一次解析的结果：`@` 左边是哪个域。
//!
//! 用户与文档叫它「域」（domain），代码沿用 `Scope`——`Domain` 已经是注册表里
//! 那条目录记录，两者不是一回事。
//!
//! 名字到根目录的映射在 [`crate::model::Domains`]；只有固定的 `work` 与 `alias` 两个域。
//! `config`、`completion` 等内置命令不是域。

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
}
