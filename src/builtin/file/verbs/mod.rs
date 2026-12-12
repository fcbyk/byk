//! `file` 的动词。
//!
//! 标 `pub(crate)` 的四个是 `byk -c add` / `byk -c remove` 借用的实现，其余只属于 `file`。

pub(super) mod clear;
pub(crate) mod clone;
pub(crate) mod deps;
pub(crate) mod destroy;
pub(super) mod help;
pub(super) mod init;
pub(super) mod json;
pub(super) mod link;
pub(super) mod merge;
pub(super) mod path;
pub(super) mod remove;
pub(super) mod rename;
pub(super) mod set;
pub(crate) mod source_load;
pub(super) mod tap;
