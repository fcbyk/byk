//! 命令边界的结果：成功后去哪里，失败时只有一条待打印的文案。
//!
//! 命令不再自己打印错误——是否已经输出过不再是调用方要猜的约定；
//! 打印与退出码集中在 [`crate::app`]。

use crate::resolve::GroupView;

pub(crate) enum Outcome {
    /// 干完了，退出码 0。
    Done,
    /// 命令自己决定的非零退出码，如 `print check` 发现问题。
    Exit(i32),
    /// 停在分组上，由页面列出子别名。
    Group(GroupView),
}

pub(crate) type CommandResult = Result<Outcome, String>;

impl Outcome {
    /// 把旧式的退出码收敛成结果：0 是完成，其余保留。
    pub(crate) fn from_code(code: i32) -> Self {
        if code == 0 {
            Self::Done
        } else {
            Self::Exit(code)
        }
    }
}
