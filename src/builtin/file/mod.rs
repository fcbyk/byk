//! `byk file`：管理一个别名文件。
//!
//! 文件里的别名仍按 `work@file.key` 精确执行；这里只管文件本身——建、改、克隆、查看。

pub(crate) mod io;
pub(crate) mod prompt;
pub(crate) mod source;
pub(crate) mod spec;
mod verbs;

use crate::builtin::file::spec::{Invocation, Verb, parse};
use crate::model::PathLayout;
use crate::utils::io::write_stdout;

use verbs::{clear, clone, destroy, help, init, json, link, merge, path, remove, rename, set};

/// 补全说明：本命令的动词或选项。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    spec::describe_verb(candidate).or_else(|| spec::describe_option(candidate))
}

/// 分发一次 `byk file <file> [command] [args...]`。
pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((token, rest)) = args.split_first() else {
        // 没给文件：这一页只讲地址怎么写，具体命令留给带文件时的那一页
        return write_stdout(help::page(layout).as_bytes());
    };
    if spec::is_help_flag(token) {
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
        Verb::Init => {
            init::run(scope, stem, args, layout).map(|path| eprintln!("Created {}", path.display()))
        }
        Verb::Destroy => destroy::run(scope, stem, args, layout).map(|outcome| match outcome {
            destroy::Outcome::Removed { path, symlink } => {
                if symlink {
                    eprintln!("Removed symlink {}", path.display());
                } else {
                    eprintln!("Removed {}", path.display());
                }
            }
            destroy::Outcome::Cancelled => eprintln!("Cancelled."),
            destroy::Outcome::Mismatch => {
                eprintln!("Confirmation does not match. Cancelled.");
            }
        }),
        Verb::Clear => clear::run(scope, stem, args, layout).map(|outcome| match outcome {
            clear::Outcome::Cleared(path) => eprintln!("Cleared {}", path.display()),
            clear::Outcome::AlreadyEmpty(path) => {
                eprintln!("Already empty: {}", path.display());
            }
            clear::Outcome::Cancelled => eprintln!("Cancelled."),
            clear::Outcome::Mismatch => {
                eprintln!("Confirmation does not match. Cancelled.");
            }
        }),
        Verb::Set => set::run(scope, stem, args, layout).map(|(path, key)| match key {
            Some(key) => eprintln!("Set {} in {}", key, path.display()),
            None => eprintln!("Set file metadata in {}", path.display()),
        }),
        Verb::Remove => remove::run(scope, stem, args, layout)
            .map(|(path, key)| eprintln!("Removed {} from {}", key, path.display())),
        Verb::Json => {
            json::run(scope, stem, args, layout).and_then(|content| write_stdout(&content))
        }
        Verb::Path => {
            path::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
        Verb::Rename => rename::run(scope, stem, args, layout)
            .map(|(from, to)| eprintln!("Renamed {} to {}", from.display(), to.display())),
        Verb::Clone => clone::run(scope, stem, args, layout),
        Verb::Merge => merge::run(scope, stem, args, layout),
        Verb::Link => link::run(scope, stem, args, layout).map(|(path, target)| {
            eprintln!("Linked {} to {}", path.display(), target.display());
        }),
        Verb::Help => {
            help::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
    }
}
