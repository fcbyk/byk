//! 对象函数读写配置项的公共实现：`cli.lang` 与 `cli.proxy.github` 共用。
//!
//! 读写都走配置 schema 的 `resolve`，非法值由 schema 报错并列出可选项。

use std::path::Path;

use crate::model::config::schema::{Intent, resolve};
use crate::model::{Config, PathLayout};

/// 读取 `setting` 当前存的值（未设置时为 schema 默认值）。
pub(super) fn read(setting: &str, layout: &PathLayout) -> Result<String, String> {
    let target = resolve(setting, layout.domains(), Intent::Read)?;
    let config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let shown = config.shown(&target, layout.domains())?;
    print_warning(shown.warning.as_deref());
    Ok(shown.value)
}

/// 写入 `setting`，返回规范化后的值；非法值由配置 schema 报错并列出可选项。
pub(super) fn write(setting: &str, layout: &PathLayout, value: &str) -> Result<String, String> {
    let target = resolve(setting, layout.domains(), Intent::Write { create: false })?;
    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let value = config.set(&target, value, layout.domains())?;
    save(&config, &layout.config_path())?;
    Ok(value)
}

pub(super) fn save(config: &Config, path: &Path) -> Result<(), String> {
    config.check_writable()?;
    crate::utils::json::write_object(path, config.object())
}

fn print_warning(warning: Option<&str>) {
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
}
