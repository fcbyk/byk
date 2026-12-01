//! `special@config`：byk 的设置文件，落在 `~/.byk/byk.config.json`。
//!
//! 所有设置共享一条点号地址（`ui.banner`、`domains.proj.path`），四个动词对它一视同仁；
//! 地址树在 [`crate::model::config::schema`]，这里只做分发与输出。

mod render;

use std::io::IsTerminal;

use serde_json::Map;

use crate::filecmd::special::VerbInfo;
use crate::model::config::schema::{self, Intent, resolve};
use crate::model::{Banner, Config, PathLayout};
use crate::utils::io::write_stdout;

/// 已注册的动词；顺序即帮助与错误提示顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "list",
        description: "Show every setting",
        usage: "",
    },
    VerbInfo {
        name: "get",
        description: "Print one value",
        usage: "<setting>",
    },
    VerbInfo {
        name: "set",
        description: "Change one value",
        usage: "<setting> <value>",
    },
    VerbInfo {
        name: "unset",
        description: "Reset one value to its default",
        usage: "<setting>",
    },
    VerbInfo {
        name: "edit",
        description: "Open the settings file in $EDITOR",
        usage: "",
    },
];

/// 帮助页顶部的装饰框现在要不要画。
///
/// `auto` 的判据是 stdout 是否终端：`byk -h | head`、脚本里取帮助、编辑器插件调用，
/// 都不该被一个框打扰。
pub(crate) fn banner_enabled(layout: &PathLayout) -> bool {
    let config = layout.config();
    print_warning(config.warning().map(str::to_string));

    match config.banner() {
        Banner::Auto => std::io::stdout().is_terminal(),
        Banner::Always => true,
        Banner::Never => false,
    }
}

/// 访问 GitHub 文件时走的通道。
///
/// 下载路径上每一处远程请求都会问一次，所以这里不打印告警——设置文件坏了由
/// `special@config` 自己提示，下载不该被一行警告打断。
pub(crate) fn channel(layout: &PathLayout) -> crate::net::Channel {
    let value = layout.config().text("net.github").unwrap_or_default();
    crate::net::Channel::parse(&value)
}

/// 补全说明：本文件的动词、选项或设置地址。
pub(crate) fn describe(_context: &[String], candidate: &str) -> Option<&'static str> {
    match candidate {
        "--new" => return Some("Register a domain that does not exist yet"),
        "--json" => return Some("Print effective settings as JSON"),
        _ => {}
    }

    VERBS
        .iter()
        .find(|info| info.name == candidate)
        .map(|info| info.description)
        .or_else(|| schema::describe(candidate))
}

/// 单个动词的帮助页。
pub(crate) fn render_verb_help(info: &VerbInfo, layout: &PathLayout) -> String {
    render::verb_help(info, &layout.config_path())
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((verb, rest)) = args.split_first() else {
        // 裸调用看设置：对设置文件来说「给我看全部」才是高频动作，
        // 「我还能做什么」交给 `-h`。
        return list(layout, false);
    };

    match verb.as_str() {
        "-h" | "--help" => write_stdout(render::help(&layout.config_path()).as_bytes()),
        "list" => list(layout, flag(rest, "--json")?),
        "get" => get(layout, single(rest, "get takes one setting name")?),
        "set" => set(layout, rest),
        "unset" => unset(layout, single(rest, "unset takes one setting name")?),
        "edit" => {
            expect_count(rest, 0, "edit takes no arguments")?;
            edit(layout)
        }
        other => Err(unknown_command(other)),
    }
}

fn list(layout: &PathLayout, as_json: bool) -> Result<(), String> {
    let config = Config::load(&layout.config_path());
    print_warning(config.warning().map(str::to_string));
    for warning in layout.domain_warnings() {
        print_warning(Some(warning.clone()));
    }
    for warning in config.value_warnings(layout.domains()) {
        print_warning(Some(warning));
    }

    let text = if as_json {
        render::json(&config, layout)?
    } else {
        render::table(&config, layout)
    };
    write_stdout(text.as_bytes())
}

fn get(layout: &PathLayout, setting: &str) -> Result<(), String> {
    let target = resolve(setting, layout.domains(), Intent::Read)?;
    let config = Config::load(&layout.config_path());
    print_warning(config.warning().map(str::to_string));

    let shown = config.shown(&target, layout.domains())?;
    print_warning(shown.warning);
    write_stdout(format!("{}\n", shown.value).as_bytes())
}

fn set(layout: &PathLayout, args: &[String]) -> Result<(), String> {
    let mut create = false;
    let mut positional = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--new" => create = true,
            other if other.starts_with('-') => {
                return Err(format!(
                    "Unknown option: {other}\nHint: `set` takes --new, then a setting and a value"
                ));
            }
            other => positional.push(other),
        }
    }
    if positional.len() != 2 {
        return Err("set takes a setting name and a value".to_string());
    }

    let target = resolve(positional[0], layout.domains(), Intent::Write { create })?;
    if create && target.field().map(|field| field.name) != Some("path") {
        return Err(
            "--new needs a path\nHint: `byk special@config set --new domains.<name>.path <path>`"
                .to_string(),
        );
    }

    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning().map(str::to_string));

    let value = config.set(&target, positional[1], layout.domains())?;
    save(&config, &layout.config_path())?;
    eprintln!("{} = {}", target.path(), value);
    Ok(())
}

fn unset(layout: &PathLayout, setting: &str) -> Result<(), String> {
    let target = resolve(setting, layout.domains(), Intent::Read)?;
    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning().map(str::to_string));

    let note = config.unset(&target)?;
    save(&config, &layout.config_path())?;
    eprintln!("{note}");
    Ok(())
}

fn edit(layout: &PathLayout) -> Result<(), String> {
    let path = layout.config_path();
    if !path.exists() {
        crate::utils::json::write_object(&path, &Map::new())?;
    }

    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".to_string());
    let mut parts = editor.split_whitespace();
    let Some(program) = parts.next() else {
        return Err("VISUAL / EDITOR does not name a program".to_string());
    };

    let status = std::process::Command::new(program)
        .args(parts)
        .arg(&path)
        .status()
        .map_err(|e| format!("Failed to run {program}: {e}"))?;
    if !status.success() {
        return Err(format!("{program} exited with {status}"));
    }

    // 编辑完还是读不懂，就得说出来——这时候写回会被拒绝
    let config = Config::load(&path);
    if let Some(warning) = config.warning() {
        return Err(warning.to_string());
    }
    for warning in config.value_warnings(layout.domains()) {
        print_warning(Some(warning));
    }
    Ok(())
}

/// 写回磁盘；model 只管文档，落盘与拒绝覆盖都在这里。
fn save(config: &Config, path: &std::path::Path) -> Result<(), String> {
    config.check_writable()?;
    crate::utils::json::write_object(path, config.object())
}

/// 只认一个开关，其余位置参数一律报错。
fn flag(args: &[String], name: &str) -> Result<bool, String> {
    let mut found = false;
    for arg in args {
        if arg == name {
            found = true;
        } else if arg.starts_with('-') {
            return Err(format!(
                "Unknown option: {arg}\nHint: `list` takes only {name}"
            ));
        } else {
            return Err("list takes no arguments".to_string());
        }
    }
    Ok(found)
}

fn single<'a>(args: &'a [String], message: &str) -> Result<&'a str, String> {
    if let Some(argument) = args.iter().find(|arg| arg.starts_with('-')) {
        return Err(format!("Unknown option: {argument}"));
    }
    expect_count(args, 1, message)?;
    Ok(&args[0])
}

fn expect_count(args: &[String], expected: usize, message: &str) -> Result<(), String> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

fn print_warning(warning: Option<String>) {
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
}

fn unknown_command(command: &str) -> String {
    format!(
        "Unknown command: {command:?}\nAvailable: {}",
        VERBS
            .iter()
            .map(|info| info.name)
            .collect::<Vec<_>>()
            .join(", ")
    )
}
