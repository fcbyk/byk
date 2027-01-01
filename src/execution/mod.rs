//! 别名执行：环境构建、交互模式、执行入口。
//!
//! 执行门面：协调环境、递归保护、交互和进程启动。
//! 执行前的只读解析在 `prepare` 子模块。

use std::io::IsTerminal;
use std::process::exit;

use crate::i18n::{tr, trf};
use crate::model::{Command, Mode, ResolvedAlias};
use crate::utils::path::resolve_working_dir;
use crate::utils::quote;

mod chain;
mod environment;
mod interactive;
mod placeholder;
mod prepare;
mod runner;

pub(crate) use prepare::{ResolvedCommand, prepare};

use self::placeholder::{collect_placeholders, resolve_exec_argv};

use chain::{inherited_stack, push_identity};
use environment::{absolutize_paths, resolve_runtime_paths};
use interactive::{
    Gate, confirm_sequence, execute_interactive_exec_impl, execute_interactive_impl,
};
use runner::{execute_direct_impl, run_exec, run_sequence};

/// 执行别名命令。变量已在扫描期替换完，这里只剩参数占位符；`--mode` 决定怎么跑
/// （`normal` 直接执行、`interactive` 逐项提示、`silent` 全静默）。
///
/// 入口先做调用链检查：允许同一别名重复进入，超过深度上限就报错退出，不把一行
/// 配置笔误变成上千个进程的进程链。`silent` 也压不住这条错误——它本来就是用来
/// 解释「命令为什么卡住」的。
pub fn execute_alias(resolved: &ResolvedAlias, args: &[String], display_source: &str) {
    let definition = resolved.definition.clone();

    let chain = match push_identity(&inherited_stack(), display_source) {
        Ok(chain) => chain,
        Err(err) => {
            eprintln!("{}", trf!("Error: {}", "错误：{}", err.message()));
            exit(1);
        }
    };
    let alias_stack = chain.join(",");

    let command = definition.command;
    let cwd = definition.cwd;
    let untrusted = resolved.untrusted;
    if untrusted && !(std::io::stdin().is_terminal() && std::io::stderr().is_terminal()) {
        eprintln!(
            "{}",
            trf!(
                "Error: untrusted alias file {} requires a terminal for confirmation\nHint: run `byk {}.trust` first",
                "错误：不可信别名文件 {} 需要终端才能确认\n提示：先运行 `byk {}.trust`",
                resolved
                    .source_path
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| resolved.source.clone()),
                resolved.source
            )
        );
        exit(1);
    }
    // 不可信文件忽略文件/分组/别名自己的 mode，一律走交互确认
    let mode = if untrusted {
        Mode::Interactive
    } else {
        definition.mode
    };

    // 相对 --paths 以配置文件所在目录为基准，与调用时的当前目录无关
    let config_dir = resolved.source_path.as_deref().and_then(|p| p.parent());
    let working_dir = resolve_working_dir(cwd.as_deref(), config_dir);
    // ${cwd_node_bin} 依赖工作目录，扫描期展开不了，这里再换成绝对路径
    let runtime_paths = resolve_runtime_paths(&resolved.paths, &working_dir);
    let custom_paths = absolutize_paths(&runtime_paths, config_dir);
    let gate = untrusted.then(|| Gate {
        source_path: resolved.source_path.as_deref(),
        stem: source_stem(&resolved.source),
        cwd: &working_dir,
        paths: &custom_paths,
        source: &resolved.source,
    });

    let announce = untrusted || should_announce(mode);
    if announce {
        if untrusted {
            eprintln!(
                "{}",
                trf!(
                    "\n! Untrusted alias file: {}",
                    "\n! 不可信别名文件：{}",
                    resolved
                        .source_path
                        .as_deref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| resolved.source.clone())
                )
            );
        }
        eprintln!("\n> {} {}", display_source, working_dir.display());
    }

    match command {
        Command::Exec(template) => {
            if mode == Mode::Interactive {
                execute_interactive_exec_impl(
                    &template,
                    args,
                    &working_dir,
                    &custom_paths,
                    &alias_stack,
                    gate.as_ref(),
                );
            }
            let argv = resolve_exec_argv(&template, args);
            if announce {
                eprintln!("> {}\n", quote::join(&argv));
            }
            run_exec(&argv, &working_dir, &custom_paths, &alias_stack);
        }
        Command::Shell(command) => {
            let placeholders = collect_placeholders(&command);
            if mode == Mode::Interactive {
                execute_interactive_impl(
                    &command,
                    args,
                    &placeholders,
                    &working_dir,
                    &custom_paths,
                    &alias_stack,
                    gate.as_ref(),
                );
            } else {
                execute_direct_impl(
                    &command,
                    args,
                    &working_dir,
                    &custom_paths,
                    announce,
                    &alias_stack,
                );
            }
        }
        Command::Sequence(paths) => {
            if mode == Mode::Interactive {
                // 整串确认：取消时一个目标都不跑（子进程自己的取消语义仍是继续下一步）
                if !confirm_sequence(&paths, gate.as_ref()) {
                    println!("{}", tr!("\nCancelled", "\n已取消"));
                    exit(if untrusted { 1 } else { 0 });
                }
                println!();
            }
            run_sequence(&paths, &resolved.source, &alias_stack);
        }
    }
}

/// 文件 key（`alias@hello`）里的文件 stem：`hello`；匿名文件为空串。
fn source_stem(source: &str) -> &str {
    source
        .split_once('@')
        .map(|(_, stem)| stem)
        .unwrap_or(source)
}

/// 提示行该不该打印：别名不是 `silent`，且 stderr 落在终端上。
///
/// 检查 stderr 而不是 stdout 是刻意的——提示行本来就写 stderr，判断「有没有人在看」
/// 得看它自己的去处。若检查 stdout，`byk build | grep error` 时管道会让 stdout
/// 不再是终端，提示被吞掉，可终端前的人其实正盯着这两行。
fn should_announce(mode: Mode) -> bool {
    mode != Mode::Silent && std::io::stderr().is_terminal()
}
