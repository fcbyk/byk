//! `byk -c config`：byk 的设置文件，落在 `~/.byk/cli/byk.config.json`。
//!
//! 所有设置共享一条点号地址（`net.github`、`domains.proj.path`），四个动词对它一视同仁；
//! 地址树在 [`crate::model::config::schema`]，这里只做分发与输出。

mod render;

use serde_json::Map;

use crate::i18n::{Text, tr, trf};
use crate::model::config::schema::{self, Intent, resolve};
use crate::model::{Config, PathLayout};
use crate::output::help::{VerbInfo, help_flag_candidates, requested_verb_help, verb_candidates};
use crate::utils::io::write_stdout;

/// 已注册的动词；顺序即帮助与错误提示顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "list",
        description: Text {
            en: "Show every setting",
            zh: "列出全部设置",
        },
        usage: Text::new("", ""),
    },
    VerbInfo {
        name: "get",
        description: Text {
            en: "Print one value",
            zh: "打印一个值",
        },
        usage: Text::new("<setting>", "<设置项>"),
    },
    VerbInfo {
        name: "set",
        description: Text {
            en: "Change one value",
            zh: "修改一个值",
        },
        usage: Text::new("<setting> <value>", "<设置项> <值>"),
    },
    VerbInfo {
        name: "unset",
        description: Text {
            en: "Reset one value to its default",
            zh: "把一个值恢复为默认值",
        },
        usage: Text::new("<setting>", "<设置项>"),
    },
    VerbInfo {
        name: "edit",
        description: Text {
            en: "Open the settings file in $VISUAL / $EDITOR",
            zh: "用 $VISUAL / $EDITOR 打开设置文件",
        },
        usage: Text::new("", ""),
    },
];

/// 补全说明：本命令的动词、选项或设置地址。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--new" => {
            return Some(tr!(
                "Register a domain that does not exist yet",
                "登记一个尚不存在的域"
            ));
        }
        "--json" => {
            return Some(tr!(
                "Print effective settings as JSON",
                "以 JSON 打印生效的设置"
            ));
        }
        _ => {}
    }

    VERBS
        .iter()
        .find(|info| info.name == candidate)
        .map(|info| info.description.get())
        .or_else(|| schema::describe(candidate))
}

/// 补全候选：动词、`get` / `set` / `unset` 的设置地址，以及 `set` 之后的值。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        // 刚敲完 `config`：`-` 开头补开关，否则补动词
        return if partial.starts_with('-') {
            help_flag_candidates(partial)
        } else {
            verb_candidates(VERBS, partial)
        };
    };
    if partial.starts_with('-') {
        return flags(verb, partial);
    }

    let positional: Vec<&String> = args[1..]
        .iter()
        .filter(|arg| !arg.starts_with('-'))
        .collect();

    match (verb, positional.len()) {
        ("get" | "set" | "unset", 0) => schema::candidates(partial, layout.domains()),
        ("set", 1) => schema::value_candidates(positional[0], partial),
        _ => Vec::new(),
    }
}

/// 本命令自己的开关：`--help` 之外，`set` 认 `--new`、`list` 认 `--json`。
fn flags(verb: &str, partial: &str) -> Vec<String> {
    let mut flags = vec!["--help", "-h"];
    match verb {
        "set" => flags.push("--new"),
        "list" => flags.push("--json"),
        _ => {}
    }
    flags
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// 单个动词的帮助页。
pub(crate) fn render_verb_help(info: &VerbInfo, layout: &PathLayout) -> String {
    render::verb_help(info, &layout.config_path())
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    // `config get -h` 是动词的帮助页，不是一次 `get`
    if let Some(info) = requested_verb_help(VERBS, args) {
        return write_stdout(render_verb_help(info, layout).as_bytes());
    }

    let Some((verb, rest)) = args.split_first() else {
        // 裸调用看设置：对设置文件来说「给我看全部」才是高频动作，
        // 「我还能做什么」交给 `-h`。
        return list(layout, false);
    };

    match verb.as_str() {
        "-h" | "--help" => write_stdout(render::help(&layout.config_path()).as_bytes()),
        "list" => list(layout, flag(rest, "--json")?),
        "get" => get(
            layout,
            single(
                rest,
                tr!("get takes one setting name", "get 只接收一个设置名"),
            )?,
        ),
        "set" => set(layout, rest),
        "unset" => unset(
            layout,
            single(
                rest,
                tr!("unset takes one setting name", "unset 只接收一个设置名"),
            )?,
        ),
        "edit" => {
            expect_count(rest, 0, tr!("edit takes no arguments", "edit 不接受参数"))?;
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
                return Err(trf!(
                    "Unknown option: {}\nHint: `set` takes --new, then a setting and a value",
                    "未知选项：{}\n提示：`set` 接受 --new，然后是一个设置名和一个值",
                    other
                ));
            }
            other => positional.push(other),
        }
    }
    if positional.len() != 2 {
        return Err(tr!(
            "set takes a setting name and a value",
            "set 需要一个设置名和一个值"
        )
        .to_string());
    }

    let target = resolve(positional[0], layout.domains(), Intent::Write { create })?;
    if create && target.field().map(|field| field.name) != Some("path") {
        return Err(
            tr!(
                "--new needs a path\nHint: `byk -c config set --new domains.<name>.path <path>`",
                "--new 需要指定的字段是 path\n提示：`byk -c config set --new domains.<name>.path <path>`"
            )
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
        return Err(tr!(
            "VISUAL / EDITOR does not name a program",
            "VISUAL / EDITOR 没有给出可执行的程序名"
        )
        .to_string());
    };

    let status = std::process::Command::new(program)
        .args(parts)
        .arg(&path)
        .status()
        .map_err(|e| trf!("Failed to run {}: {}", "运行 {} 失败：{}", program, e))?;
    if !status.success() {
        return Err(trf!("{} exited with {}", "{} 退出：{}", program, status));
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
            return Err(trf!(
                "Unknown option: {}\nHint: `list` takes only {}",
                "未知选项：{}\n提示：`list` 只接受 {}",
                arg,
                name
            ));
        } else {
            return Err(tr!("list takes no arguments", "list 不接受参数").to_string());
        }
    }
    Ok(found)
}

fn single<'a>(args: &'a [String], message: &str) -> Result<&'a str, String> {
    if let Some(argument) = args.iter().find(|arg| arg.starts_with('-')) {
        return Err(trf!("Unknown option: {}", "未知选项：{}", argument));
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
    trf!(
        "Unknown command: {:?}\nAvailable: {}",
        "未知命令：{:?}\n可用命令：{}",
        command,
        VERBS
            .iter()
            .map(|info| info.name)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        (temp, layout)
    }

    #[test]
    fn completes_verbs() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&[]), "", &layout),
            vec!["list", "get", "set", "unset", "edit"]
        );
        assert_eq!(complete(&words(&[]), "s", &layout), vec!["set"]);
    }

    #[test]
    fn completes_setting_paths() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["get"]), "", &layout),
            vec!["lang", "net.", "domains."]
        );
        assert_eq!(
            complete(&words(&["set"]), "net.", &layout),
            vec!["net.github"]
        );
        // `--new` 在路径之前，不影响后面的候选
        assert_eq!(
            complete(&words(&["set", "--new"]), "", &layout),
            vec!["lang", "net.", "domains."]
        );
    }

    #[test]
    fn completes_values_after_a_path() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["set", "net.github"]), "", &layout),
            vec!["direct", "ghproxy"]
        );
        assert_eq!(
            complete(&words(&["set", "lang"]), "", &layout),
            vec!["auto", "en", "zh"]
        );
        // 路径与整数没有候选
        assert!(complete(&words(&["set", "domains.alias.path"]), "", &layout).is_empty());
        // 值已给：不再补
        assert!(complete(&words(&["set", "net.github", "direct"]), "", &layout).is_empty());
    }

    #[test]
    fn completes_flags() {
        let (_temp, layout) = fixture();

        assert_eq!(complete(&words(&[]), "-", &layout), vec!["--help", "-h"]);
        assert_eq!(
            complete(&words(&["set"]), "--", &layout),
            vec!["--help", "--new"]
        );
        assert_eq!(
            complete(&words(&["list"]), "--", &layout),
            vec!["--help", "--json"]
        );
        assert!(complete(&words(&["list"]), "", &layout).is_empty());
    }
}
