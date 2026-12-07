//! `byk file`：改 byk 的文件。
//!
//! 目标有三种：别名文件（`work@name` / `alias@name` / 域）、byk 设置（`config`）、
//! 当前 shell 的启动文件（`shell`）。文件里的别名仍按 `--scope` 执行；这里只管文件本身。

pub(crate) mod complete;
pub(crate) mod config;
pub(crate) mod io;
pub(crate) mod prompt;
pub(crate) mod shell;
pub(crate) mod source;
pub(crate) mod spec;
pub(crate) mod tap;
mod verbs;

use crate::builtin::file::spec::{Invocation, Special, Verb, is_help_flag, parse, special};
use crate::model::PathLayout;
use crate::output::help::VerbInfo;
use crate::utils::io::write_stdout;

use verbs::{
    add, clear, clone, deps, destroy, help, init, json, link, merge, path, remove, rename, set,
};

/// 补全说明：本命令的目标、动词或选项。
pub(crate) fn describe(context: &[String], candidate: &str) -> Option<&'static str> {
    let Some(target) = context.first().map(String::as_str) else {
        return spec::describe_target(candidate);
    };

    match special(target) {
        Some(Special::Config) => config::describe(&context[1..], candidate),
        Some(Special::Tap) => tap::describe(candidate),
        Some(Special::Shell) => shell::describe(candidate),
        None => {
            if context.get(1).map(String::as_str) == Some("deps") {
                spec::describe_subcommand(candidate)
            } else {
                spec::describe_verb(candidate).or_else(|| spec::describe_option(candidate))
            }
        }
    }
}

/// 补全说明：某个选项在 `file` 里的意思（`--paths` 在别处也出现过，含义不同）。
pub(crate) fn describe_option(candidate: &str) -> Option<&'static str> {
    spec::describe_option(candidate)
}

/// 分发一次 `byk file <target> [command] [args...]`。
pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((token, rest)) = args.split_first() else {
        // 没给目标：这一页讲能改哪些文件，具体命令留给选了目标的那一页
        return write_stdout(help::page(layout).as_bytes());
    };
    if is_help_flag(token) {
        return write_stdout(help::page(layout).as_bytes());
    }

    match special(token) {
        Some(Special::Config) => {
            if let Some(info) = requested_verb_help(config::VERBS, rest) {
                return write_stdout(config::render_verb_help(info, layout).as_bytes());
            }
            config::run(rest, layout)
        }
        Some(Special::Tap) => {
            if let Some(info) = requested_verb_help(tap::VERBS, rest) {
                return write_stdout(tap::render_verb_help(info, layout).as_bytes());
            }
            tap::run(rest, layout)
        }
        Some(Special::Shell) => {
            if let Some(info) = requested_verb_help(shell::VERBS, rest) {
                return write_stdout(shell::render_verb_help(info).as_bytes());
            }
            shell::run(rest, layout)
        }
        None => match parse(layout, token, rest) {
            Ok(invocation) => dispatch(&invocation, layout),
            Err(error) => Err(error.render(token, layout)),
        },
    }
}

/// 动词后任意位置出现 `-h` / `--help` 时，返回该动词。
///
/// 只认注册过的动词：`byk file config bogus -h` 仍交给分发层报 `Unknown command`，
/// 与别名文件先校验动词、再看帮助开关的顺序一致。
fn requested_verb_help(verbs: &'static [VerbInfo], args: &[String]) -> Option<&'static VerbInfo> {
    let (verb, rest) = args.split_first()?;
    let info = verbs.iter().find(|info| info.name == verb.as_str())?;
    rest.iter().any(|arg| is_help_flag(arg)).then_some(info)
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
            destroy::Outcome::Removed {
                path,
                symlink,
                link,
            } => {
                // 符号链接与单链接文件删的都只是入口，目标的依赖目录不能跟着没
                if !symlink && !link {
                    deps::remove_dir(&path);
                }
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
        Verb::Add => add::run(scope, stem, args, layout)
            .map(|(path, key)| eprintln!("Added {} to {}", key, path.display())),
        Verb::Remove => remove::run(scope, stem, args, layout)
            .map(|(path, key)| eprintln!("Removed {} from {}", key, path.display())),
        Verb::Json => {
            json::run(scope, stem, args, layout).and_then(|content| write_stdout(&content))
        }
        Verb::Path => {
            path::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
        Verb::Rename => {
            let new_stem = args.first().cloned();
            rename::run(scope, stem, args, layout).map(|(from, to, link)| {
                if new_stem.is_some() && !link {
                    deps::rename_dir(&from, &to);
                }
                eprintln!("Renamed {} to {}", from.display(), to.display());
            })
        }
        Verb::Clone => clone::run(scope, stem, args, layout),
        Verb::Merge => merge::run(scope, stem, args, layout),
        Verb::Link => link::run(scope, stem, args, layout).map(|(path, target)| {
            eprintln!("Linked {} to {}", path.display(), target.display());
        }),
        Verb::Deps => match deps::run(scope, stem, args, layout) {
            // 安装过程自己打完输出，这里不用再报一遍
            Ok(deps::Outcome::Installed) => Ok(()),
            Ok(deps::Outcome::Removed { dir }) => {
                eprintln!("Removed {}", dir.display());
                Ok(())
            }
            Ok(deps::Outcome::Status(text)) => write_stdout(text.as_bytes()),
            Ok(deps::Outcome::Cancelled) => {
                eprintln!("Cancelled.");
                Ok(())
            }
            Ok(deps::Outcome::Mismatch) => {
                eprintln!("Confirmation does not match. Cancelled.");
                Ok(())
            }
            Err(message) => Err(message),
        },
        Verb::Help => {
            help::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
    }
}
