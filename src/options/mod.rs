//! 内置选项处理器：check / paths / version，以及 `byk <group>` 的子别名清单。
//!
//! 整页帮助不在这里：`-h` 与裸 `byk` 共用 [`crate::dashboard`] 那一份。

pub mod check;
pub mod help;
pub mod paths;
pub mod version;
