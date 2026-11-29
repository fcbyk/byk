//! `--paths` 输出：byk 实际使用的目录，以及每个文件域下的别名文件。

use std::path::PathBuf;

use colored::Colorize;

use crate::model::{PathLayout, Scope};
use crate::resolve;

/// 文件分组之间的分隔线；不带标题，域靠 key 的 `<域名>@` 前缀区分。
const SEPARATOR: &str = "---------------------------";

/// 渲染 CLI 目录与别名文件位置。
pub fn run(layout: &PathLayout) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let domains: Vec<Vec<(String, PathBuf)>> = layout
        .domains()
        .iter()
        .map(|domain| {
            let scope = Scope::Named(domain.name.clone());
            resolve::list_alias_files(&domain.root, &scope)
        })
        .collect();
    let local = resolve::list_alias_files(&cwd, &Scope::Work);

    println!();
    println!("{}: {}", "CLI Home".yellow(), layout.root_dir.display());
    println!("{}: {}", "Alias".yellow(), layout.alias_dir().display());
    println!("{}: {}", "Config".yellow(), layout.config_path().display());
    println!("{}: {}", "Workdir".yellow(), cwd.display());

    for files in &domains {
        render_files(files);
    }
    render_files(&local);
    println!();
    0
}

/// 输出一组文件；空组直接跳过，避免没有文件时留下孤立的分隔线。
fn render_files(files: &[(String, PathBuf)]) {
    if files.is_empty() {
        return;
    }

    println!("{}", SEPARATOR.dimmed());
    for (key, path) in files {
        println!("{}: {}", key.yellow(), path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_does_not_panic() {
        let layout = PathLayout::new();
        run(&layout);
    }
}
