//! 共享数据结构：别名文件类型与 CLI 路径布局。

pub(crate) mod config;
mod paths;
mod types;

pub(crate) use config::Config;
pub(crate) use paths::ALIAS_BASE_SETTING;
pub use paths::PathLayout;
pub use types::*;
