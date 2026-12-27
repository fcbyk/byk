//! `byk alias.file`：改一个别名文件。
//!
//! 目标只有别名文件（`work@name` / `alias@name` / 域）。文件里的别名仍按 `--scope`
//! 执行；这里只管文件本身。

pub(crate) mod complete;
pub(crate) mod io;
pub(crate) mod prompt;
pub(crate) mod source;
pub(crate) mod spec;
pub(crate) mod verbs;

use crate::builtin::file::spec::{Invocation, Verb, is_help_flag, parse};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::utils::io::write_stdout;

use verbs::{clear, clone, destroy, help, init, json, link, merge, path, remove, rename, set};

/// 补全说明：本命令的动词或选项。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    spec::describe_verb(candidate).or_else(|| spec::describe_option(candidate))
}

/// 补全说明：某个选项在 `file` 里的意思（`--paths` 在别处也出现过，含义不同）。
pub(crate) fn describe_option(candidate: &str) -> Option<&'static str> {
    spec::describe_option(candidate)
}

/// 分发一次 `byk alias.file <target> [command] [args...]`。
pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((token, rest)) = args.split_first() else {
        // 没给目标：这一页讲怎么寻址一个别名文件，具体命令留给给了目标的那一页
        return write_stdout(help::page(layout).as_bytes());
    };
    if is_help_flag(token) {
        return write_stdout(help::page(layout).as_bytes());
    }

    match parse(layout, token, rest) {
        Ok(invocation) => dispatch(&invocation, layout),
        Err(error) => Err(error.render(token, layout)),
    }
}

fn dispatch(command: &Invocation, layout: &PathLayout) -> Result<(), String> {
    let args = command.args.as_slice();
    let scope = &command.scope;
    let stem = &command.stem;

    match command.verb {
        Verb::Init => init::run(scope, stem, args, layout)
            .map(|path| eprintln!("{}", trf!("Created {}", "已创建 {}", path.display()))),
        Verb::Destroy => destroy::run(scope, stem, args, layout).map(|outcome| match outcome {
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
        Verb::Clear => clear::run(scope, stem, args, layout).map(|outcome| match outcome {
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
        Verb::Set => set::run(scope, stem, args, layout).map(|(path, key)| match key {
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
        Verb::Remove => remove::run(scope, stem, args, layout).map(|(path, key)| {
            eprintln!(
                "{}",
                trf!("Removed {} from {}", "已从 {} 移除 {}", key, path.display())
            )
        }),
        Verb::Json => {
            json::run(scope, stem, args, layout).and_then(|content| write_stdout(&content))
        }
        Verb::Path => {
            path::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
        Verb::Rename => rename::run(scope, stem, args, layout).map(|(from, to, _)| {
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
        Verb::Clone => clone::run(scope, stem, args, layout),
        Verb::Merge => merge::run(scope, stem, args, layout),
        Verb::Link => link::run(scope, stem, args, layout).map(|(path, target)| {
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
            help::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
    }
}
