//! 对象模式复用的共享核心模块：`check`、`completion`、`curl`、`file`、`hash`、`list`、
//! `paths`、`resolve`、`skill`。
//!
//! 旧 `-c` 内置命令分发器已移除；这里只做模块声明，后续模块重排会再调整归属。

pub(crate) mod check;
pub(crate) mod completion;
pub(crate) mod curl;
pub(crate) mod file;
pub(crate) mod hash;
pub(crate) mod list;
pub(crate) mod paths;
pub(crate) mod resolve;
pub(crate) mod skill;
