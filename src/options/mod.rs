//! 全局早退选项：只剩 `-v`。
//!
//! `--paths` 与 `--check` 已并入 `byk print`：它们和 `__api__` 曾是同一件事的
//! 两个面，文本与 JSON 各走一条路，字段迟早对不上。
//!
//! 整页不在这里：`-h` 与裸 `byk` 共用 [`crate::overview`] 那一份。

pub mod version;
