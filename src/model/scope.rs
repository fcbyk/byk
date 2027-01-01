//! 一次解析的结果：`@` 左边是哪个域。
//!
//! 只有两个内置域：`work`（当前目录）与 `alias`（`~/.fcbyk/alias`）。两者都不能改配置、
//! 不能改目录、不能改是否合并。`config`、`completion` 等内置命令不是域。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// 当前工作目录
    Work,
    /// 全局别名目录 `~/.fcbyk/alias`
    Alias,
}

impl Scope {
    /// 全部内置域；顺序即帮助、报错与补全里的展示顺序。
    pub(crate) const ALL: [Scope; 2] = [Scope::Work, Scope::Alias];

    pub(crate) fn name(&self) -> &str {
        match self {
            Scope::Work => "work",
            Scope::Alias => "alias",
        }
    }

    /// 完整写法，用于拼 key 与提示文案。
    pub(crate) fn token(&self) -> String {
        format!("{}@", self.name())
    }
}
