//! 共享数据结构：别名文件类型与 CLI 路径布局。

pub(crate) mod config;
mod keys;
mod paths;
pub(crate) mod taps;
mod types;

pub(crate) use config::Config;
pub(crate) use keys::{build_file_key, display_alias_identity, display_identity};
pub use paths::PathLayout;
pub use types::*;
