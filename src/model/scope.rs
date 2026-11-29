//! 一次解析的结果：`@` 左边是哪个域。
//!
//! 用户与文档叫它「域」（domain），代码沿用 `Scope`——`Domain` 已经是注册表里
//! 那条目录记录，两者不是一回事：`special` 是域但没有目录。
//!
//! 名字到根目录的映射在 [`crate::model::Domains`]；`work` 与 `special` 是结构性的
//! 内置域，其余由注册表提供，名字可以随时改。

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// 当前工作目录
    Work,
    /// 非别名的特殊文件（config / tap / shell）
    Special,
    /// 命名域，如默认域 `alias`
    Named(String),
}

impl Scope {
    pub(crate) fn name(&self) -> &str {
        match self {
            Scope::Work => "work",
            Scope::Special => "special",
            Scope::Named(name) => name,
        }
    }

    /// 完整写法，用于拼 key 与提示文案。
    pub(crate) fn token(&self) -> String {
        format!("{}@", self.name())
    }

    /// 面向 `__api__` JSON 的小写名。
    pub(crate) fn as_str(&self) -> &str {
        self.name()
    }

    /// 只识别 `special@` 并返回后面的名字。
    ///
    /// 特殊文件不属于任何目录域，判断它不需要域注册表。
    pub(crate) fn special_stem(token: &str) -> Option<&str> {
        let (head, rest) = token.split_once('@')?;
        (!head.is_empty() && "special".starts_with(head)).then_some(rest)
    }
}
