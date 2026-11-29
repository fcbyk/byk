//! `$deps` 的纯逻辑：声明解析、计划、布局与路径。
//!
//! 本子模块不 import 项目内其他模块；所有输入都是已展开的数据或路径参数。

mod layout;
mod parse;
mod path;
mod plan;

pub(crate) use layout::{
    NODE_MODULES, VENV_DIR, deps_dir, deps_dir_var, node_modules_bin, venv_bin,
};
pub(crate) use parse::parse_deps;
pub(crate) use path::{freeze_src, pending_var};
pub(crate) use plan::plan_entries;
