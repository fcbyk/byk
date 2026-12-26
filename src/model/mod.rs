//! 共享数据结构：别名文件类型与 CLI 路径布局。

pub(crate) mod config;
mod domain;
mod keys;
mod paths;
mod scope;
mod types;

pub(crate) use config::Config;
pub(crate) use domain::{DEFAULT_DOMAIN, Domain, domain_description, validate_domain_name};
pub(crate) use keys::build_file_key;
pub use paths::PathLayout;
pub(crate) use scope::Scope;
pub use types::*;
