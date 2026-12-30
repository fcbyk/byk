//! `byk alias.file`：改一个任意路径的别名文件。
//!
//! 目标是别名文件路径（可省略 `.byk.json`，目录表示其下的 `.byk.json`）。
//! `ref.<name>` / `alias.anon` 的文件命令复用同一套动词实现，只是目标换成了 base 目录里的文件。

pub(crate) mod complete;
pub(crate) mod io;
pub(crate) mod source;
pub(crate) mod spec;
pub(crate) mod verbs;

use std::path::PathBuf;

use crate::file::io::path::Target;
use crate::file::spec::{Verb, is_help_flag, parse};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::utils::io::write_stdout;

use verbs::{clear, clone, destroy, help, init, json, link, merge, path, remove, rename, set};

/// 分发一次 `byk alias.file <path> [command] [args...]`。
pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((token, rest)) = args.split_first() else {
        // 没给目标：这一页讲怎么寻址一个别名文件，具体命令留给给了目标的那一页
        return write_stdout(help::page().as_bytes());
    };
    if is_help_flag(token) {
        return write_stdout(help::page().as_bytes());
    }
    if token.starts_with('-') {
        return Err(trf!("Unknown option: {}", "未知选项：{}", token));
    }

    let path = target_path_from_spec(token)?;
    let target = Target::for_path(path);
    match parse(rest) {
        Ok(invocation) => dispatch_verb(&target, invocation.verb, &invocation.args, layout),
        Err(error) => Err(error.render()),
    }
}

/// 按命令行路径定位目标；允许指向尚未创建的文件（`init` 用）。
fn target_path_from_spec(spec: &str) -> Result<PathBuf, String> {
    let path = crate::resolve::locate_target_file(spec).map_err(|error| error.alias_message())?;
    let valid = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".byk.json"))
        .is_some_and(crate::resolve::validate_filename);
    if !valid {
        return Err(trf!(
            "not an alias file: {} (expected <name>.byk.json)",
            "不是别名文件：{}（应为 <name>.byk.json）",
            path.display()
        ));
    }
    Ok(path)
}

/// 执行一个文件动词；`alias.file` 与 `ref.<name>` / `alias.anon` 共用。
pub(crate) fn dispatch_verb(
    target: &Target,
    verb: Verb,
    args: &[String],
    layout: &PathLayout,
) -> Result<(), String> {
    match verb {
        Verb::Init => init::run(target, args, layout)
            .map(|path| eprintln!("{}", trf!("Created {}", "已创建 {}", path.display()))),
        Verb::Destroy => destroy::run(target, args, layout).map(|outcome| match outcome {
            destroy::Outcome::Removed { path, symlink } => {
                if symlink {
                    eprintln!(
                        "{}",
                        trf!("Removed symlink {}", "已移除符号链接 {}", path.display())
                    );
                } else {
                    eprintln!("{}", trf!("Removed {}", "已移除 {}", path.display()));
                }
            }
            destroy::Outcome::Cancelled => {
                eprintln!("{}", tr!("Cancelled.", "已取消。"))
            }
            destroy::Outcome::Mismatch => {
                eprintln!(
                    "{}",
                    tr!(
                        "Confirmation does not match. Cancelled.",
                        "确认内容不匹配，已取消。"
                    )
                );
            }
        }),
        Verb::Clear => clear::run(target, args, layout).map(|outcome| match outcome {
            clear::Outcome::Cleared(path) => {
                eprintln!("{}", trf!("Cleared {}", "已清空 {}", path.display()))
            }
            clear::Outcome::AlreadyEmpty(path) => {
                eprintln!(
                    "{}",
                    trf!("Already empty: {}", "已经是空文件：{}", path.display())
                );
            }
            clear::Outcome::Cancelled => {
                eprintln!("{}", tr!("Cancelled.", "已取消。"))
            }
            clear::Outcome::Mismatch => {
                eprintln!(
                    "{}",
                    tr!(
                        "Confirmation does not match. Cancelled.",
                        "确认内容不匹配，已取消。"
                    )
                );
            }
        }),
        Verb::Set => set::run(target, args, layout).map(|(path, key)| match key {
            Some(key) => eprintln!(
                "{}",
                trf!("Set {} in {}", "已在 {} 中设置 {}", key, path.display())
            ),
            None => eprintln!(
                "{}",
                trf!(
                    "Set file metadata in {}",
                    "已设置文件元数据：{}",
                    path.display()
                )
            ),
        }),
        Verb::Remove => remove::run(target, args, layout).map(|(path, key)| {
            eprintln!(
                "{}",
                trf!("Removed {} from {}", "已从 {} 移除 {}", key, path.display())
            )
        }),
        Verb::Json => json::run(target, args, layout).and_then(|content| write_stdout(&content)),
        Verb::Path => {
            path::run(target, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
        Verb::Rename => rename::run(target, args, layout).map(|(from, to, _)| {
            eprintln!(
                "{}",
                trf!(
                    "Renamed {} to {}",
                    "已将 {} 重命名为 {}",
                    from.display(),
                    to.display()
                )
            )
        }),
        Verb::Clone => clone::run(target, args, layout),
        Verb::Merge => merge::run(target, args, layout),
        Verb::Link => link::run(target, args, layout).map(|(path, target)| {
            eprintln!(
                "{}",
                trf!(
                    "Linked {} to {}",
                    "已将 {} 链接到 {}",
                    path.display(),
                    target.display()
                )
            );
        }),
        Verb::Help => {
            help::run(target, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
    }
}
