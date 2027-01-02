//! 文件对象方法：`byk <文件地址>.<方法>` 改一个别名文件。
//!
//! 目标只有别名文件（`work@name` / `alias@name` / 域）。文件里的别名按文件地址
//! 执行；这里只管文件本身。它不属于内置命令表（`byk .file` 是未知命令），
//! 由 `app` 的 `Route::Scope` 在地址后带方法时调用。

pub(crate) mod complete;
pub(crate) mod io;
pub(crate) mod prompt;
pub(crate) mod source;
pub(crate) mod spec;
pub(crate) mod verbs;

use crate::file::spec::{Invocation, Verb, is_help_flag, unknown_verb_message};
use crate::i18n::{tr, trf};
use crate::model::{PathLayout, Scope};
use crate::utils::io::write_stdout;

use verbs::{
    clear, clone, destroy, help, init, json, link, merge, path, remove, rename, set, trust,
};

/// 补全说明：某个选项在文件方法里的意思（`--paths` 在别处也出现过，含义不同）。
pub(crate) fn describe_option(candidate: &str) -> Option<&'static str> {
    spec::describe_option(candidate)
}

/// 分发一次 `byk <地址>.<方法> [args...]`；地址已由路由层解析并校验。
///
/// 空方法（尾点）与 `.help` 同义：显示这个文件的管理页。
pub(crate) fn run_method(
    scope: &Scope,
    stem: &str,
    method: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(), String> {
    let verb = if method.is_empty() {
        Verb::Help
    } else {
        let Some(verb) = Verb::parse(method) else {
            return Err(unknown_method_message(scope, stem, method));
        };
        verb
    };

    // `-h` / `--help` 出现在方法之后：显示那个方法的帮助，而不是把它当参数
    let (verb, args) = if verb != Verb::Help && args.iter().any(|arg| is_help_flag(arg)) {
        (Verb::Help, vec![method.to_string()])
    } else {
        (verb, args.to_vec())
    };

    dispatch(
        &Invocation {
            scope: *scope,
            stem: stem.to_string(),
            verb,
            args,
        },
        layout,
    )
}

/// 未知方法：列出可用方法，并提示文件里的别名用空格寻址。
fn unknown_method_message(scope: &Scope, stem: &str, method: &str) -> String {
    trf!(
        "{}\nHint: to run an alias from this file, use {} <key>",
        "{}\n提示：要运行这个文件里的别名，请用 {} <key>",
        unknown_verb_message(method),
        format!("{}{}", scope.token(), stem)
    )
}

fn dispatch(command: &Invocation, layout: &PathLayout) -> Result<(), String> {
    let args = command.args.as_slice();
    let scope = &command.scope;
    let stem = &command.stem;

    match command.verb {
        Verb::Init => init::run(scope, stem, args, layout)
            .map(|path| eprintln!("{}", trf!("Created {}", "已创建 {}", path.display()))),
        Verb::Destroy => destroy::run(scope, stem, args, layout).map(|outcome| match outcome {
            destroy::Outcome::Removed {
                path,
                symlink,
                deps,
            } => {
                if symlink {
                    eprintln!(
                        "{}",
                        trf!("Removed symlink {}", "已移除符号链接 {}", path.display())
                    );
                } else {
                    eprintln!("{}", trf!("Removed {}", "已移除 {}", path.display()));
                }
                if let Some(deps) = deps {
                    eprintln!(
                        "{}",
                        trf!(
                            "Removed dependency directory {}",
                            "已删除依赖目录 {}",
                            deps.display()
                        )
                    );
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
        Verb::Rename => rename::run(scope, stem, args, layout).map(|(from, to, _, deps)| {
            eprintln!(
                "{}",
                trf!(
                    "Renamed {} to {}",
                    "已将 {} 重命名为 {}",
                    from.display(),
                    to.display()
                )
            );
            if let Some(deps) = deps {
                eprintln!(
                    "{}",
                    trf!(
                        "Moved dependency directory {}",
                        "已移动依赖目录 {}",
                        deps.display()
                    )
                );
            }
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
        Verb::Trust => trust::run_trust(scope, stem, args, layout).map(|outcome| match outcome {
            trust::Outcome::Trusted(path) => {
                eprintln!("{}", trf!("Trusted {}", "已信任 {}", path.display()))
            }
            trust::Outcome::AlreadyTrusted(path) => {
                eprintln!(
                    "{}",
                    trf!("Already trusted: {}", "本来就已受信任：{}", path.display())
                )
            }
            trust::Outcome::Cancelled => eprintln!("{}", tr!("Cancelled.", "已取消。")),
            trust::Outcome::Mismatch => eprintln!(
                "{}",
                tr!(
                    "Confirmation does not match. Cancelled.",
                    "确认内容不匹配，已取消。"
                )
            ),
            trust::Outcome::Untrusted(_) | trust::Outcome::AlreadyUntrusted(_) => {}
        }),
        Verb::Untrust => {
            trust::run_untrust(scope, stem, args, layout).map(|outcome| match outcome {
                trust::Outcome::Untrusted(path) => {
                    eprintln!(
                        "{}",
                        trf!(
                            "Marked {} as untrusted",
                            "已把 {} 标记为不可信",
                            path.display()
                        )
                    )
                }
                trust::Outcome::AlreadyUntrusted(path) => eprintln!(
                    "{}",
                    trf!("Already untrusted: {}", "本来就不可信：{}", path.display())
                ),
                trust::Outcome::Cancelled | trust::Outcome::Mismatch => {}
                trust::Outcome::Trusted(_) | trust::Outcome::AlreadyTrusted(_) => {}
            })
        }
        Verb::Help => {
            help::run(scope, stem, args, layout).and_then(|text| write_stdout(text.as_bytes()))
        }
    }
}
