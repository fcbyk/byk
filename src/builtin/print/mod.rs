//! `byk -c print`：打印 byk 自己知道的事，从不运行别名、从不写磁盘。
//!
//! 请求分两种输出形态（见 [`requests::Shape`]）：报告有两套形态、`--json` 可切；
//! 直出只有一种，`--json` 在那里是错误。`paths <name>` 从报告里取一个裸值，
//! 同样拒绝 `--json`。
//!
//! stdout 只放数据，错误与警告走 stderr 并以非零码退出。

mod alias;
mod check;
mod direct;
mod layout;
mod page;
mod paths;
mod requests;
mod resolve;

use serde::Serialize;

use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::utils::io::write_stdout;
use crate::utils::json;

use requests::{
    PATH_DESCRIPTIONS, PATH_NAMES, REQUESTS, RequestInfo, SHELLS, Shape, find, json_option,
};

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let Some((request, args)) = args.split_first() else {
        return out(&page::index());
    };

    // `--json` 属于子命令，必须写在它后面
    if request == json_option().0 {
        return Err(tr!(
            "--json must follow the request (run `byk -c print --help`)",
            "`--json` 必须写在请求之后（运行 `byk -c print --help`）"
        )
        .to_string());
    }

    if is_help_flag(request) {
        if !args.is_empty() {
            return Err(tr!("help takes no arguments", "help 不接受参数").to_string());
        }
        return out(&page::index());
    }

    let Some(info) = find(request) else {
        return Err(unknown_request(request));
    };

    dispatch(info, args, layout).map_err(|message| trf!("{}: {}", "{}：{}", info.name, message))
}

fn dispatch(info: &RequestInfo, args: &[String], layout: &PathLayout) -> Result<i32, String> {
    let (json, args) = strip_json(info, args);

    if args.first().is_some_and(|token| is_help_flag(token)) {
        if args.len() > 1 {
            return Err(tr!("help takes no arguments", "help 不接受参数").to_string());
        }
        return out(&page::request(info));
    }

    if json && info.shape != Shape::Report {
        return Err(json_refusal(info.name));
    }

    match info.name {
        "alias" => alias::run(&args, layout),
        "paths" => paths::run(&args, json, layout),
        "check" => check::run(&args, json, layout),
        "resolve" => resolve::run(&args, json, layout),
        "completion" => direct::completion(&args),
        "candidates" => direct::candidates(&args, layout),
        name => unreachable!("unregistered print request: {name}"),
    }
}

/// 剥掉 `--json` 并报出有没有要求过它。
///
/// 边界随请求而异：`resolve` 在 `<key>` 之后把词递给别名，所以只剥 key 之前；
/// `candidates` 收到的每个词都可能是正在补的那个，`--json` 在那里只是一个候选。
fn strip_json(info: &RequestInfo, args: &[String]) -> (bool, Vec<String>) {
    match info.name {
        "candidates" => (false, args.to_vec()),
        "resolve" => strip_json_until_key(args),
        _ => {
            let mut json = false;
            let mut rest = Vec::with_capacity(args.len());
            for arg in args {
                if arg == json_option().0 {
                    json = true;
                } else {
                    rest.push(arg.clone());
                }
            }
            (json, rest)
        }
    }
}

/// `resolve` 的边界：`--scope <file>` 成对跳过，第一个非开关是 key，之后不再剥。
fn strip_json_until_key(args: &[String]) -> (bool, Vec<String>) {
    let mut json = false;
    let mut rest = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == json_option().0 {
            json = true;
            index += 1;
            continue;
        }
        if arg == "--scope" {
            rest.push(arg.clone());
            if let Some(value) = args.get(index + 1) {
                rest.push(value.clone());
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        if arg.starts_with('-') {
            rest.push(arg.clone());
            index += 1;
            continue;
        }
        // 第一个非开关词是 key（对未知的 `--scope` 取值也一样）：
        // 从这里往后全是别名的参数，原样交出去
        rest.extend_from_slice(&args[index..]);
        break;
    }
    (json, rest)
}

/// 值/直出请求被塞了 `--json`：说清楚没有第二种形态，并指一条有 JSON 的路。
fn json_refusal(name: &str) -> String {
    let why = match name {
        "completion" => tr!(
            "a shell script has no JSON form",
            "shell 脚本没有 JSON 形态"
        ),
        "candidates" => tr!(
            "one candidate per line has no JSON form",
            "逐行候选没有 JSON 形态"
        ),
        _ => tr!("this request has no JSON form", "这个请求没有 JSON 形态"),
    };
    trf!("{}; --json does not apply", "{}；--json 不适用", why)
}

fn unknown_request(name: &str) -> String {
    trf!(
        "unknown request {:?}\n  Run `byk -c print` to list requests.",
        "未知请求 {:?}\n  运行 `byk -c print` 查看请求列表。",
        name
    )
}

fn is_help_flag(token: &str) -> bool {
    matches!(token, "-h" | "--help")
}

/// 打印文本；退出码留给调用方。
pub(super) fn out(text: &str) -> Result<i32, String> {
    write_stdout(text.as_bytes())?;
    Ok(0)
}

/// 打印 JSON（带结尾换行）。
pub(super) fn out_json<T: Serialize>(value: &T) -> Result<i32, String> {
    let text = json::pretty(value)?;
    write_stdout(format!("{}\n", text).as_bytes())?;
    Ok(0)
}

/// 补全说明：请求名、`--json`、`paths` 的取值与 `completion` 的 shell。
pub(crate) fn describe(context: &[String], candidate: &str) -> Option<&'static str> {
    let Some(request) = context.first() else {
        if candidate == json_option().0 {
            return Some(json_option().1);
        }
        return requests::describe(candidate);
    };

    match request.as_str() {
        "paths" | "path" => PATH_DESCRIPTIONS
            .iter()
            .find(|(name, _)| *name == candidate)
            .map(|(_, description)| description.get()),
        "completion" => SHELLS.contains(&candidate).then_some(tr!(
            "A shell byk can register completion for",
            "byk 可注册补全的 shell"
        )),
        _ => requests::options(request)
            .into_iter()
            .find(|(flag, _)| flag.split(' ').next() == Some(candidate))
            .map(|(_, description)| description),
    }
}

/// `print` 之后的补全候选：请求名，或某个请求的取值。
///
/// 返回值是 `Some(..)` 就表示这些词归 `print` 解释，调用方不再按别名补全。
pub(crate) fn complete(args: &[String], partial: &str) -> Option<Vec<String>> {
    let Some(request) = args.first() else {
        return Some(if partial.starts_with('-') {
            candidate_flags(None, partial)
        } else {
            REQUESTS
                .iter()
                .map(|info| info.name)
                .filter(|name| name.starts_with(partial))
                .map(str::to_string)
                .collect()
        });
    };

    if partial.starts_with('-') {
        return Some(candidate_flags(Some(request), partial));
    }

    Some(match request.as_str() {
        "paths" => PATH_NAMES
            .iter()
            .filter(|name| name.starts_with(partial))
            .map(|name| (*name).to_string())
            .collect(),
        "completion" => SHELLS
            .iter()
            .filter(|shell| shell.starts_with(partial))
            .map(|shell| (*shell).to_string())
            .collect(),
        _ => Vec::new(),
    })
}

/// `-` 开头的候选：请求自己的开关，或 `print` 这一层只有 `--json` 与帮助。
fn candidate_flags(request: Option<&String>, partial: &str) -> Vec<String> {
    let flags: Vec<String> = match request {
        Some(request) => requests::options(request)
            .into_iter()
            .map(|(flag, _)| flag)
            .collect(),
        None => vec![json_option().0.to_string(), "--help, -h".to_string()],
    };

    // `--help, -h` 是一条说明里的两种写法，逐个拆开再过滤
    flags
        .iter()
        .flat_map(|flag| flag.split(", "))
        .map(str::to_string)
        .filter(|flag| flag.starts_with(partial))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_json_call(args: &[&str], name: &str) -> (bool, Vec<String>) {
        let info = find(name).unwrap();
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        strip_json(info, &owned)
    }

    #[test]
    fn reports_strip_json_anywhere() {
        let (json, rest) = strip_json_call(&["--json", "root"], "paths");
        assert!(json);
        assert_eq!(rest, ["root"]);
    }

    #[test]
    fn resolve_stops_at_the_key() {
        let (json, rest) = strip_json_call(&["--json", "dev", "--json"], "resolve");
        assert!(json);
        assert_eq!(rest, ["dev", "--json"]);
    }

    #[test]
    fn resolve_keeps_scope_value_intact() {
        let (json, rest) = strip_json_call(
            &["--scope", "work@ops", "--json", "dev", "build"],
            "resolve",
        );
        assert!(json);
        assert_eq!(rest, ["--scope", "work@ops", "dev", "build"]);
    }

    #[test]
    fn resolve_passes_alias_args_through() {
        let (json, rest) = strip_json_call(&["dev", "build", "--env", "--json"], "resolve");
        assert!(!json);
        assert_eq!(rest, ["dev", "build", "--env", "--json"]);
    }

    #[test]
    fn candidates_never_treats_json_as_a_flag() {
        let (json, rest) = strip_json_call(&["--json"], "candidates");
        assert!(!json);
        assert_eq!(rest, ["--json"]);
    }

    #[test]
    fn json_before_the_request_is_an_error() {
        let error = run(
            &["--json".into(), "paths".into()],
            &PathLayout::with_name("fcbyk_test_print"),
        )
        .unwrap_err();
        assert!(error.contains("must follow the request"), "{error}");
    }

    #[test]
    fn refusals_name_the_request() {
        let error = run(
            &["completion".into(), "zsh".into(), "--json".into()],
            &PathLayout::with_name("fcbyk_test_print"),
        )
        .unwrap_err();
        assert!(error.contains("--json does not apply"), "{error}");
    }

    #[test]
    fn unknown_request_points_at_the_page() {
        let error = run(&["nope".into()], &PathLayout::with_name("fcbyk_test_print")).unwrap_err();
        assert!(error.contains("unknown request"), "{error}");
    }

    #[test]
    fn help_takes_no_arguments() {
        let error = run(
            &["paths".into(), "-h".into(), "x".into()],
            &PathLayout::with_name("fcbyk_test_print"),
        )
        .unwrap_err();
        assert!(error.contains("help takes no arguments"), "{error}");
    }
}
