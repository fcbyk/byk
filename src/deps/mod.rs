//! `$deps` 子系统：类型、声明解析、计划、布局与安装执行。
//!
//! 本模块是依赖图叶子：除网络的 `crate::net` 外，不 import 项目内其他模块。

pub(crate) mod apply;
pub(crate) mod spec;
pub(crate) mod types;

pub(crate) use apply::system_python;
pub(crate) use spec::{
    GITIGNORE, check_conflicts, deps_dir, freeze_src, node_modules_bin, parse_deps, pending_var,
    plan_entries, venv_bin,
};
pub(crate) use types::{Declaration, Origin};
