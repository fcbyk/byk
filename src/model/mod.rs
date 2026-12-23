//! 共享数据结构：别名文件类型与 CLI 路径布局。

pub(crate) mod config;
mod keys;
mod paths;
mod types;

pub(crate) use config::Config;
pub(crate) use keys::{build_file_key, display_identity, stem_of_key};
pub use paths::PathLayout;
pub use types::*;
