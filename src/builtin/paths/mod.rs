//! `byk -c paths`：byk 在 CLI 主目录里用的三个位置。
//!
//! 只回答「在哪」：不扫别名文件、不创建任何东西。单个别名文件的路径走
//! `byk -c file <目标> path`，所以这里不接受任何名字。

use std::collections::BTreeMap;
use std::path::PathBuf;

use colored::Colorize;
use serde::Serialize;

use crate::i18n::{Text, tr, trf};
use crate::model::{PathLayout, Scope};
use crate::output::table;
use crate::resolve;
use crate::utils::io::write_stdout;
use crate::utils::json;

const USAGE: Text = Text::new("byk -c paths [OPTIONS]", "byk -c paths [选项]");

/// `paths` 的返回体：CLI 主目录下的三个位置，字段名与文本标签一一对应。
#[derive(Serialize)]
struct PathsResponse {
    root: PathBuf,
    alias: PathBuf,
    config: PathBuf,
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--json" => Some(tr!(
            "Print the same data as JSON instead of text",
            "以 JSON 打印同样的数据，而不是文本"
        )),
        "alias-files" => Some(tr!(
            "Print the absolute paths of every scanned alias file",
            "打印每个扫描到的别名文件的绝对路径"
        )),
        "--help" | "-h" => Some(tr!("Show this help", "显示此帮助")),
        _ => None,
    }
}

/// `alias-files` 是位置参数，`--json`/`-h` 是选项；`-` 开头时补本命令的选项。
pub(crate) fn complete(_args: &[String], partial: &str) -> Vec<String> {
    ["alias-files", "--json", "--help", "-h"]
        .into_iter()
        .filter(|candidate| candidate.starts_with(partial))
        .map(str::to_string)
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let mut json = false;
    let mut alias_files = false;
    let mut show_help = false;
    let mut extras: Vec<&str> = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => show_help = true,
            "--json" => json = true,
            "alias-files" => alias_files = true,
            other => extras.push(other),
        }
    }

    if show_help {
        if let Some(extra) = extras.first() {
            return Err(trf!(
                "help takes no arguments, got {:?}",
                "help 不接受参数，多出 {:?}",
                extra
            ));
        }
        return write_stdout(help().as_bytes());
    }

    if alias_files {
        if extras.len() > 1 {
            return Err(trf!(
                "`paths alias-files` takes at most one domain, got {}",
                "`paths alias-files` 最多接一个域名，多出 {}",
                extras.join(" ")
            ));
        }
        let domain = extras.first().copied();
        if let Some(flag) = domain.filter(|word| word.starts_with('-')) {
            return Err(trf!(
                "Unknown option: {}\nHint: run `byk -c paths -h`",
                "未知选项：{}\n提示：运行 `byk -c paths -h`",
                flag
            ));
        }
        return report_alias_files(json, domain, layout);
    }

    if let Some(extra) = extras.first() {
        if extra.starts_with('-') {
            return Err(trf!(
                "Unknown option: {}\nHint: run `byk -c paths -h`",
                "未知选项：{}\n提示：运行 `byk -c paths -h`",
                extra
            ));
        }
        if json {
            return Err(trf!(
                "`paths` only takes `--json`, got an extra: {}",
                "`paths` 只接受 `--json`，多出：{}",
                extra
            ));
        }
        // 旧的 `paths <name>` 已经去掉：取单个文件的路径交给 `file`
        return Err(trf!(
            "`paths` takes no arguments, got {:?}\nHint: use `byk -c file <target> path` for one alias file's path",
            "`paths` 不接受参数，多出：{:?}\n提示：取单个别名文件的路径用 `byk -c file <目标> path`",
            extra
        ));
    }

    report(json, layout)
}

/// 输出三个 CLI 位置（文本或 JSON）；对象模式 `cli.paths` 复用这一份实现。
pub(crate) fn report(json: bool, layout: &PathLayout) -> Result<(), String> {
    let response = response(layout);
    if json {
        return write_stdout(json::pretty_line(&response)?.as_bytes());
    }
    write_stdout(render(&response).as_bytes())
}

fn response(layout: &PathLayout) -> PathsResponse {
    PathsResponse {
        root: layout.root_dir.clone(),
        alias: layout.alias_dir(),
        config: layout.config_path(),
    }
}

/// 三个位置一行一个；前后各一空行，与其它内置命令的报告同形。
fn render(response: &PathsResponse) -> String {
    let mut output = String::from("\n");
    output.push_str(&format!(
        "{}: {}\n",
        tr!("CLI Home", "CLI 主目录").yellow(),
        response.root.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Alias", "别名").yellow(),
        response.alias.display()
    ));
    output.push_str(&format!(
        "{}: {}\n",
        tr!("Config", "配置").yellow(),
        response.config.display()
    ));
    output.push('\n');
    output
}

/// 一个域的一组别名文件：域名字 + `(文件 key, 绝对路径)`，组内按 key 排序。
#[derive(Debug)]
struct DomainGroup {
    name: String,
    files: Vec<(String, PathBuf)>,
}

/// 文件分组之间的分隔线；不带标题，域靠 key 的 `<域名>@` 前缀区分。
const SEPARATOR: &str = "---------------------------";

/// 可选域名：`work` 加所有命名域。
fn domain_names(layout: &PathLayout) -> Vec<String> {
    let mut names = vec![Scope::Work.name().to_string()];
    names.extend(layout.domains().names().map(str::to_string));
    names
}

fn unknown_domain(name: &str, layout: &PathLayout) -> String {
    trf!(
        "unknown domain {:?} (expected one of: {})",
        "未知域 {:?}（可选：{}）",
        name,
        domain_names(layout).join(", ")
    )
}

/// 按域切段扫描别名文件：先命名域后当前目录，各自按 key 排序，空域跳过。
fn alias_file_groups(layout: &PathLayout) -> Vec<DomainGroup> {
    let mut groups = Vec::new();
    for domain in layout.domains().iter() {
        let scope = Scope::Named(domain.name.clone());
        let files = resolve::list_alias_files(&domain.root, &scope);
        if !files.is_empty() {
            groups.push(DomainGroup {
                name: domain.name.clone(),
                files,
            });
        }
    }
    let workdir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let files = resolve::list_alias_files(&workdir, &Scope::Work);
    if !files.is_empty() {
        groups.push(DomainGroup {
            name: Scope::Work.name().to_string(),
            files,
        });
    }
    groups
}

/// 输出扫描到的别名文件路径（文本或 JSON）；对象模式 `cli.alias.paths` 复用这一份实现。
pub(crate) fn report_alias_files(
    json: bool,
    domain: Option<&str>,
    layout: &PathLayout,
) -> Result<(), String> {
    let groups = alias_file_groups(layout);

    // 先确认域名确实存在；存在但为空则返回空，而不是报「未知域」。
    if let Some(name) = domain
        && !domain_names(layout).iter().any(|known| known == name)
    {
        return Err(unknown_domain(name, layout));
    }

    if json {
        // 单域打印该域的 map 对象；全部域则打印 `域名 -> map` 的对象。
        return match domain {
            Some(name) => {
                let map: BTreeMap<String, PathBuf> = groups
                    .iter()
                    .find(|group| group.name == name)
                    .map(|group| group.files.iter().cloned().collect())
                    .unwrap_or_default();
                write_stdout(json::pretty_line(&map)?.as_bytes())
            }
            None => {
                let object: BTreeMap<String, BTreeMap<String, PathBuf>> = groups
                    .iter()
                    .map(|group| (group.name.clone(), group.files.iter().cloned().collect()))
                    .collect();
                write_stdout(json::pretty_line(&object)?.as_bytes())
            }
        };
    }

    let selected: Vec<&DomainGroup> = match domain {
        None => groups.iter().collect(),
        Some(name) => groups.iter().filter(|group| group.name == name).collect(),
    };
    write_stdout(render_alias_files(&selected).as_bytes())
}

/// 一组一段，从第二段起在段前用横线分隔；每段内 `key: 绝对路径` 一行一个，前后各一空行。
fn render_alias_files(groups: &[&DomainGroup]) -> String {
    let mut output = String::from("\n");
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            output.push_str(&format!("{}\n", SEPARATOR.dimmed()));
        }
        for (key, path) in &group.files {
            output.push_str(&format!("{}: {}\n", key.as_str().yellow(), path.display()));
        }
    }
    output.push('\n');
    output
}

fn options() -> Vec<(String, &'static str)> {
    vec![
        (
            "--json".to_string(),
            tr!(
                "Print the same data as JSON instead of text",
                "以 JSON 打印同样的数据，而不是文本"
            ),
        ),
        (
            "--help, -h".to_string(),
            tr!("Show this help", "显示此帮助"),
        ),
    ]
}

fn help() -> String {
    let mut output = String::from("\n");
    output.push_str(tr!(
        "Print the directories byk uses under its CLI home.\n\nNothing is scanned and nothing is created; for one alias file's path use `byk -c file <target> path`.\n\n",
        "打印 byk 在 CLI 主目录里使用的目录。\n\n不扫描别名文件，也不创建任何东西；取单个别名文件的路径用 `byk -c file <目标> path`。\n\n"
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&format!(
        "  {}  {}\n\n",
        "alias-files [DOMAIN]".cyan().bold(),
        tr!(
            "Print the absolute paths of every scanned alias file, optionally limited to one domain",
            "打印每个扫描到的别名文件的绝对路径，可限定某个域"
        )
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &options()));
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_builtin_paths")
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next();
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    #[test]
    fn response_matches_the_three_labels() {
        let layout = layout();
        let value = serde_json::to_value(response(&layout)).unwrap();
        assert_eq!(
            value,
            json!({
                "root": layout.root_dir,
                "alias": layout.alias_dir(),
                "config": layout.config_path(),
            })
        );
    }

    #[test]
    fn render_is_blank_padded_and_has_no_files() {
        let text = strip_ansi(&render(&response(&layout())));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[0], "");
        assert_eq!(lines[4], "");
        assert_eq!(lines[1].split(':').next(), Some("CLI Home"));
        assert_eq!(lines[2].split(':').next(), Some("Alias"));
        assert_eq!(lines[3].split(':').next(), Some("Config"));
    }

    #[test]
    fn positional_arguments_point_at_file_path() {
        let error = run(&args(&["root"]), &layout()).unwrap_err();
        assert!(error.contains("takes no arguments"), "{error}");
        assert!(error.contains("byk -c file <target> path"), "{error}");
    }

    #[test]
    fn unknown_options_name_the_flag() {
        let error = run(&args(&["--bogus"]), &layout()).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
    }

    #[test]
    fn json_refuses_extra_words() {
        let error = run(&args(&["--json", "root"]), &layout()).unwrap_err();
        assert!(error.contains("only takes `--json`"), "{error}");
    }

    #[test]
    fn help_takes_no_arguments() {
        let error = run(&args(&["-h", "extra"]), &layout()).unwrap_err();
        assert!(error.contains("help takes no arguments"), "{error}");
    }

    #[test]
    fn known_options_run() {
        let layout = layout();
        assert!(run(&[], &layout).is_ok());
        assert!(run(&args(&["--json"]), &layout).is_ok());
        assert!(run(&args(&["-h"]), &layout).is_ok());
        assert!(run(&args(&["--help"]), &layout).is_ok());
    }

    #[test]
    fn completion_offers_flags_and_alias_files() {
        assert_eq!(complete(&[], "-"), vec!["--json", "--help", "-h"]);
        assert_eq!(complete(&[], "--j"), vec!["--json"]);
        assert_eq!(complete(&[], "alias"), vec!["alias-files"]);
        assert!(complete(&[], "root").is_empty());
    }

    #[test]
    fn render_alias_files_separates_domains() {
        let groups = [
            DomainGroup {
                name: "alias".to_string(),
                files: vec![(
                    "alias@ops".to_string(),
                    PathBuf::from("/tmp/alias/ops.byk.json"),
                )],
            },
            DomainGroup {
                name: "work".to_string(),
                files: vec![(
                    "work@hello".to_string(),
                    PathBuf::from("/tmp/work/hello.byk.json"),
                )],
            },
        ];
        let selected: Vec<&DomainGroup> = groups.iter().collect();
        let text = strip_ansi(&render_alias_files(&selected));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[0], "");
        assert_eq!(lines[4], "");
        assert_eq!(lines[1].split(':').next(), Some("alias@ops"));
        assert!(lines[1].ends_with("/tmp/alias/ops.byk.json"), "{text}");
        assert_eq!(lines[2], SEPARATOR);
        assert_eq!(lines[3].split(':').next(), Some("work@hello"));

        // 单个域时没有分隔线。
        let text = strip_ansi(&render_alias_files(&[&groups[1]]));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert_eq!(lines[1].split(':').next(), Some("work@hello"));
        assert!(!text.contains(SEPARATOR), "{text}");
    }

    #[test]
    fn alias_file_groups_keep_each_domain_apart() {
        let root = tempfile::tempdir().unwrap();
        let alias_dir = root.path().join("alias");
        let other_dir = root.path().join("other");
        std::fs::create_dir_all(&alias_dir).unwrap();
        std::fs::create_dir_all(&other_dir).unwrap();

        let hi = alias_dir.join("hi.byk.json");
        let ops = other_dir.join("ops.byk.json");
        std::fs::write(&hi, "{}").unwrap();
        std::fs::write(&ops, "{}").unwrap();

        let cli_dir = root.path().join("cli");
        std::fs::create_dir_all(&cli_dir).unwrap();
        let config = json!({ "domains": { "other": other_dir.to_string_lossy() } });
        std::fs::write(cli_dir.join("byk.config.json"), config.to_string()).unwrap();

        let layout = PathLayout::from_dirs(root.path().to_path_buf(), alias_dir.clone());
        let groups = alias_file_groups(&layout);

        assert!(
            groups.iter().any(|g| g.name == "alias"
                && g.files == vec![("alias@hi".to_string(), hi.clone())]),
            "{groups:?}"
        );
        assert!(
            groups
                .iter()
                .any(|g| g.name == "other"
                    && g.files == vec![("other@ops".to_string(), ops.clone())]),
            "{groups:?}"
        );
    }

    #[test]
    fn alias_files_rejects_unknown_domain() {
        let layout = layout();
        let error = run(&args(&["alias-files", "none"]), &layout).unwrap_err();
        assert!(error.contains("unknown domain"), "{error}");
    }

    #[test]
    fn alias_files_option_order_is_flexible() {
        let layout = layout();
        assert!(run(&args(&["alias-files"]), &layout).is_ok());
        assert!(run(&args(&["--json", "alias-files"]), &layout).is_ok());
        assert!(run(&args(&["alias-files", "--json"]), &layout).is_ok());
        // 域名参数可跟在 alias-files 后面，`--json` 也可夹在任意位置。
        assert!(run(&args(&["alias-files", "work"]), &layout).is_ok());
        assert!(run(&args(&["--json", "alias-files", "work"]), &layout).is_ok());
        assert!(run(&args(&["alias-files", "work", "--json"]), &layout).is_ok());
        // 域名最多一个，多出报错。
        assert!(run(&args(&["alias-files", "work", "alias"]), &layout).is_err());
    }
}
