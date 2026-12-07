//! `$deps` 的安装执行：资产下载、解压、pip/npm 与同步清单。
//!
//! 本子模块只依赖 `deps::spec` / `deps::types` 与 `crate::net`，不 import 其他项目模块。

mod install;
mod packages;
mod remove;
mod status;
pub(crate) mod sync;

pub(crate) use install::{apply_removals, install_asset_bytes, install_declaration, plan_removals};
pub(crate) use packages::{
    install_npm, install_pip, installed_pip_packages, npm_package_installed, npm_package_name,
    pip_package_name, system_python,
};
pub(crate) use remove::{remove_all, remove_dir, rename_dir};
pub(crate) use status::inspect;

/// 依赖条数的文案；安装前的标题与安装后的总结共用。
pub(crate) fn count_files(count: usize) -> String {
    if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    }
}
