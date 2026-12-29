//! 共享数据结构：别名文件类型与 CLI 路径布局。

pub(crate) mod config;
mod keys;
mod paths;
mod scope;
mod types;

pub(crate) use config::Config;
pub(crate) use keys::build_file_label;
pub(crate) use paths::AliasSource;
pub use paths::PathLayout;
pub(crate) use scope::Scope;
pub use types::*;
