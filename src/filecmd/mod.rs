//! 文件命令路由：`work@file` / `alias@file` 归别名文件命令，`special@<name>` 归特殊文件命令，
//! 两者都在别名查找之前处理。

pub(crate) mod io;
pub(crate) mod prompt;
pub(crate) mod source;
pub(crate) mod spec;
pub(crate) mod special;
mod verbs;

use crate::filecmd::spec::{FileCommand, ParseResult, Verb, parse};
use crate::model::PathLayout;
use crate::utils::io::write_stdout;

use verbs::{
    add, clear, clone, deps, destroy, help, init, json, link, merge, path, remove, rename, set,
};

/// 命中文件命令时返回退出码；未命中返回 `None`，交由别名查找。
pub(crate) fn run(command_name: &str, args: &[String], layout: &PathLayout) -> Option<i32> {
    match parse(layout, command_name, args) {
        ParseResult::NotFileCommand => None,
        ParseResult::Command(command) => Some(dispatch(&command, layout)),
        ParseResult::System { stem, args } => {
            // 特殊文件的成功没有回调，`Ok(())` 就是退出码 0
            Some(match special::run(&stem, &args, layout) {
                Ok(()) => 0,
                Err(message) => fail(message),
            })
        }
        ParseResult::Error(err) => Some(fail(err.render(command_name, layout))),
    }
}

/// 统一的失败出口：文案已经组装好，这里只负责打印和退出码。
fn fail(message: String) -> i32 {
    eprintln!("{}", message);
    1
}

fn dispatch(command: &FileCommand, layout: &PathLayout) -> i32 {
    let args = command.args.as_slice();
    let scope = &command.scope;
    let result = match command.verb {
        Verb::Init => init::run(scope, &command.stem, args, layout).map(|path| {
            eprintln!("Created {}", path.display());
        }),
        Verb::Destroy => {
            destroy::run(scope, &command.stem, args, layout).map(|outcome| match outcome {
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
            })
        }
        Verb::Clear => {
            clear::run(scope, &command.stem, args, layout).map(|outcome| match outcome {
                clear::Outcome::Cleared(path) => eprintln!("Cleared {}", path.display()),
                clear::Outcome::AlreadyEmpty(path) => {
                    eprintln!("Already empty: {}", path.display());
                }
                clear::Outcome::Cancelled => eprintln!("Cancelled."),
                clear::Outcome::Mismatch => {
                    eprintln!("Confirmation does not match. Cancelled.");
                }
            })
        }
        Verb::Set => set::run(scope, &command.stem, args, layout).map(|(path, key)| match key {
            Some(key) => eprintln!("Set {} in {}", key, path.display()),
            None => eprintln!("Set file metadata in {}", path.display()),
        }),
        Verb::Add => add::run(scope, &command.stem, args, layout)
            .map(|(path, key)| eprintln!("Added {} to {}", key, path.display())),
        Verb::Remove => remove::run(scope, &command.stem, args, layout)
            .map(|(path, key)| eprintln!("Removed {} from {}", key, path.display())),
        Verb::Json => {
            json::run(scope, &command.stem, args, layout).and_then(|content| write_stdout(&content))
        }
        Verb::Path => path::run(scope, &command.stem, args, layout)
            .and_then(|text| write_stdout(text.as_bytes())),
        Verb::Rename => {
            let new_stem = args.first().cloned();
            rename::run(scope, &command.stem, args, layout).map(|(from, to, link)| {
                if new_stem.is_some() && !link {
                    deps::rename_dir(&from, &to);
                }
                eprintln!("Renamed {} to {}", from.display(), to.display());
            })
        }
        Verb::Clone => clone::run(scope, &command.stem, args, layout),
        Verb::Merge => merge::run(scope, &command.stem, args, layout),
        Verb::Link => link::run(scope, &command.stem, args, layout).map(|(path, target)| {
            eprintln!("Linked {} to {}", path.display(), target.display());
        }),
        Verb::Deps => match deps::run(scope, &command.stem, args, layout) {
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
        Verb::Help => help::run(scope, &command.stem, args, layout)
            .and_then(|text| write_stdout(text.as_bytes())),
    };

    match result {
        Ok(()) => 0,
        Err(message) => fail(message),
    }
}
