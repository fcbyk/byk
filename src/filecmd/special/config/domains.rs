//! `special@config domain`：登记、改根、注销额外的文件域。
//!
//! 只动 `config.json` 的 `domains`，磁盘上的目录与别名文件一概不碰。
//! 名字与路径的初判在这里做（要让用户当场看到错），解析侧的容错在
//! [`crate::model::parse_domains`]——手写坏了的条目由那边跳过并告警。

use std::path::{Path, PathBuf};

use colored::Colorize;
use serde_json::{Map, Value};

use crate::filecmd::special::{VerbInfo, help_options, render_section, store};
use crate::model::validate_domain_name;
use crate::model::{DEFAULT_DOMAIN, DOMAINS_KEY, DomainSpec, PathLayout, Scope, parse_domains};
use crate::resolve;
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;
use crate::utils::path::expand_home;

use super::print_warning;

/// 已注册的子命令；顺序即帮助、错误提示与补全顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "list",
        description: "Show every file domain",
        usage: "",
    },
    VerbInfo {
        name: "add",
        description: "Register a file domain",
        usage: "<name> <path>",
    },
    VerbInfo {
        name: "set",
        description: "Change a domain's root, merge flag, or priority",
        usage: "<name> <path>",
    },
    VerbInfo {
        name: "remove",
        description: "Unregister a domain; files stay on disk",
        usage: "<name>",
    },
];

const BASE: &str = "byk special@config domain";

const USAGE: &str = "byk special@config domain [OPTIONS] [COMMAND] [ARGS]...";

/// 子命令名，补全与错误提示共用。
pub(crate) fn names() -> Vec<&'static str> {
    VERBS.iter().map(|info| info.name).collect()
}

pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    VERBS
        .iter()
        .find(|info| info.name == candidate)
        .map(|info| info.description)
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let path = layout.config_path();

    let Some((verb, rest)) = args.split_first() else {
        return print_table(&path, layout);
    };

    match verb.as_str() {
        "-h" | "--help" => write_stdout(render_help(&path).as_bytes()),
        "list" => {
            let (positional, _) = split_flags(rest)?;
            expect(positional.len(), 0, "list takes no arguments")?;
            print_table(&path, layout)
        }
        "add" => add(&path, rest),
        "set" => set(&path, rest),
        "remove" => remove(&path, rest),
        other => Err(unknown_subcommand(other)),
    }
}

/// 选项：`--merge` / `--no-merge` 与 `--priority <数字>`。
#[derive(Default)]
struct Flags {
    merge: Option<bool>,
    priority: Option<i32>,
}

/// 拆出选项；其余 `-` 开头的一律报错，避免手滑被当路径。
fn split_flags(args: &[String]) -> Result<(Vec<&str>, Flags), String> {
    let mut positional = Vec::new();
    let mut flags = Flags::default();
    let mut remaining = args.iter();

    while let Some(arg) = remaining.next() {
        match arg.as_str() {
            "--merge" => flags.merge = Some(true),
            "--no-merge" => flags.merge = Some(false),
            "--priority" => {
                let Some(raw) = remaining.next() else {
                    return Err("--priority needs a number".to_string());
                };
                flags.priority = Some(raw.parse::<i32>().map_err(|_| {
                    format!("Invalid priority: {raw:?}\nHint: use a 32-bit integer")
                })?);
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "Unknown option: {other}\nHint: only --merge / --no-merge / --priority"
                ));
            }
            other => positional.push(other),
        }
    }

    Ok((positional, flags))
}

fn add(path: &Path, args: &[String]) -> Result<(), String> {
    let (positional, flags) = split_flags(args)?;
    expect(positional.len(), 2, "add takes a name and a path")?;
    let (name, raw) = (positional[0], positional[1]);

    validate_name(name)?;
    let root = existing_dir(raw)?;

    let (mut object, warning) = store::read_object(path);
    print_warning(warning);
    let current = current_domains(&object)?;
    if name == DEFAULT_DOMAIN || current.iter().any(|spec| spec.name == name) {
        return Err(format!(
            "Domain {:?} is already registered\nHint: use `{BASE} set {name} <path>` to change its root",
            name
        ));
    }

    // 新域默认不进合并空间：`byk <key>` 保持可预期，想加进去得写 `--merge`
    let merge = flags.merge.unwrap_or(false);
    let priority = flags.priority.unwrap_or(0);
    write_domain(&mut object, name, &root, merge, priority)?;
    store::write_object(path, &object)?;
    eprintln!(
        "{} -> {}{}{}",
        name,
        root.display(),
        merge_note(merge).dimmed(),
        priority_note(priority).dimmed()
    );
    Ok(())
}

fn set(path: &Path, args: &[String]) -> Result<(), String> {
    let (positional, flags) = split_flags(args)?;
    expect(positional.len(), 2, "set takes a name and a path")?;
    let (name, raw) = (positional[0], positional[1]);

    validate_name(name)?;
    let root = existing_dir(raw)?;

    let (mut object, warning) = store::read_object(path);
    print_warning(warning);
    let current = current_domains(&object)?;
    // 默认域不在表里也能 set：它天然存在，merge 恒为真
    let existing = current
        .iter()
        .find(|spec| spec.name == name)
        .map(|spec| (spec.merge, spec.priority))
        .or_else(|| (name == DEFAULT_DOMAIN).then_some((true, 0)));
    let Some((existing_merge, existing_priority)) = existing else {
        return Err(format!(
            "Unknown domain: {name}\nHint: `{BASE} add {name} <path>` registers it"
        ));
    };

    if name == DEFAULT_DOMAIN && flags.merge == Some(false) {
        return Err(format!(
            "The default domain {:?} always joins bare lookups\nHint: only `--priority` applies to it",
            name
        ));
    }

    // 没提的选项保持原值
    let merge = flags.merge.unwrap_or(existing_merge) || name == DEFAULT_DOMAIN;
    let priority = flags.priority.unwrap_or(existing_priority);
    write_domain(&mut object, name, &root, merge, priority)?;
    store::write_object(path, &object)?;
    eprintln!(
        "{} -> {}{}{}",
        name,
        root.display(),
        merge_note(merge).dimmed(),
        priority_note(priority).dimmed()
    );
    Ok(())
}

fn remove(path: &Path, args: &[String]) -> Result<(), String> {
    let (positional, flags) = split_flags(args)?;
    expect(positional.len(), 1, "remove takes a domain name")?;
    if flags.merge.is_some() || flags.priority.is_some() {
        return Err("remove takes only a domain name".to_string());
    }
    let name = positional[0];

    if name == DEFAULT_DOMAIN {
        return Err(format!(
            "Cannot remove the default domain {:?}\nHint: `{BASE} set {name} <path>` points it elsewhere",
            name
        ));
    }

    let (mut object, warning) = store::read_object(path);
    print_warning(warning);
    let Some(domains) = domains_mut(&mut object)? else {
        return Err(format!("Unknown domain: {name}"));
    };
    if domains.remove(name).is_none() {
        return Err(format!(
            "Unknown domain: {name}\nHint: `{BASE} list` shows what is registered"
        ));
    }

    let empty = domains.is_empty();
    if empty {
        object.remove(DOMAINS_KEY);
    }
    store::write_object(path, &object)?;
    eprintln!("Removed {}", name);
    Ok(())
}

fn validate_name(name: &str) -> Result<(), String> {
    if !validate_domain_name(name) {
        return Err(format!(
            "Invalid domain name: {:?}\nHint: a lowercase letter first, then letters, digits, `-` or `_`",
            name
        ));
    }
    if name == "work" || name == "special" {
        return Err(format!(
            "Domain name {:?} is reserved\nHint: `work@` and `special@` are built in",
            name
        ));
    }
    Ok(())
}

/// 根目录必须已经存在：打错字当场报，否则表现是「这个域一个文件都没有」。
fn existing_dir(raw: &str) -> Result<PathBuf, String> {
    let root = expand_home(raw);
    if !root.is_absolute() {
        return Err(format!(
            "Invalid path: {:?}\nHint: use an absolute path or `~/...`",
            raw
        ));
    }
    if !root.is_dir() {
        return Err(format!(
            "Not a directory: {}\nHint: the root must already exist",
            root.display()
        ));
    }
    Ok(root)
}

/// 当前登记过的域；`domains` 不是对象时直接报错，不覆盖用户的文件。
fn current_domains(object: &Map<String, Value>) -> Result<Vec<DomainSpec>, String> {
    match object.get(DOMAINS_KEY) {
        None | Some(Value::Object(_)) => {}
        Some(_) => {
            return Err(format!(
                "{:?} must be a JSON object in the settings file; fix it first",
                DOMAINS_KEY
            ));
        }
    }
    let (specs, warnings) = parse_domains(object.get(DOMAINS_KEY));
    for warning in warnings {
        print_warning(Some(warning));
    }
    Ok(specs)
}

fn domains_mut(object: &mut Map<String, Value>) -> Result<Option<&mut Map<String, Value>>, String> {
    match object.get_mut(DOMAINS_KEY) {
        None => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(format!(
            "{:?} must be a JSON object in the settings file; fix it first",
            DOMAINS_KEY
        )),
    }
}

fn write_domain(
    object: &mut Map<String, Value>,
    name: &str,
    root: &Path,
    merge: bool,
    priority: i32,
) -> Result<(), String> {
    let entry = object
        .entry(DOMAINS_KEY.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(domains) = entry.as_object_mut() else {
        return Err(format!(
            "{:?} must be a JSON object in the settings file; fix it first",
            DOMAINS_KEY
        ));
    };

    let path = Value::String(root.to_string_lossy().into_owned());
    // 字符串是「只给根」的简写：不合并、优先级 0。默认域要写明 `merge`，
    // 否则那条看着像退出了合并。
    let value = if priority == 0 && !merge && name != DEFAULT_DOMAIN {
        path
    } else {
        let mut fields = Map::new();
        fields.insert("path".to_string(), path);
        if merge {
            fields.insert("merge".to_string(), Value::Bool(true));
        }
        if priority != 0 {
            fields.insert("priority".to_string(), Value::Number(priority.into()));
        }
        Value::Object(fields)
    };
    domains.insert(name.to_string(), value);
    Ok(())
}

fn merge_note(merge: bool) -> &'static str {
    if merge { "  (joins bare lookups)" } else { "" }
}

fn priority_note(priority: i32) -> String {
    if priority == 0 {
        String::new()
    } else {
        format!("  (priority {priority})")
    }
}

fn expect(actual: usize, expected: usize, message: &str) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

fn print_table(path: &Path, layout: &PathLayout) -> Result<(), String> {
    for warning in layout.domain_warnings() {
        print_warning(Some(warning.clone()));
    }

    let mut rows: Vec<Row> = layout
        .domains()
        .iter()
        .map(|domain| {
            let scope = Scope::Named(domain.name.clone());
            Row {
                name: domain.name.clone(),
                root: domain.root.clone(),
                files: resolve::list_alias_files(&domain.root, &scope).len(),
                note: note_for(&domain.name, domain.merge, domain.priority),
            }
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));

    let mut output = String::from("\n");
    output.push_str(&format!(
        "{} {}\n\n",
        "FilePath:".green().bold(),
        path.display()
    ));

    let name_width = rows
        .iter()
        .map(|row| get_display_width(&row.name))
        .max()
        .unwrap_or(0);
    let line_width = rows
        .iter()
        .map(|row| get_display_width(&row.line()))
        .max()
        .unwrap_or(0);

    for row in &rows {
        output.push_str(&format!(
            "  {}{}  {}",
            row.name.cyan().bold(),
            " ".repeat(name_width - get_display_width(&row.name)),
            row.line(),
        ));
        if !row.note.is_empty() {
            let padding = " ".repeat(line_width - get_display_width(&row.line()));
            output.push_str(&format!(
                "{}{}",
                padding,
                format!("  {}", row.note).dimmed()
            ));
        }
        output.push('\n');
    }

    if rows.is_empty() {
        output.push_str("  (no domains)\n");
    }

    write_stdout(output.as_bytes())
}

struct Row {
    name: String,
    root: PathBuf,
    files: usize,
    note: String,
}

impl Row {
    fn line(&self) -> String {
        let noun = if self.files == 1 { "file" } else { "files" };
        format!("{}  {} {}", self.root.display(), self.files, noun)
    }
}

fn note_for(name: &str, merge: bool, priority: i32) -> String {
    let mut parts = Vec::new();
    if name == DEFAULT_DOMAIN {
        parts.push("default domain (root changeable)".to_string());
    } else if !merge {
        parts.push("exact calls only".to_string());
    }
    if priority != 0 {
        parts.push(format!("priority {priority}"));
    }
    parts.join(", ")
}

fn unknown_subcommand(command: &str) -> String {
    format!(
        "Unknown command: {:?}\nAvailable: {}",
        command,
        names().join(", ")
    )
}

pub(super) fn render_help(path: &Path) -> String {
    let commands: Vec<(String, &'static str)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description))
        .collect();
    let mut options = help_options();
    options.insert(
        0,
        (
            "--priority <n>".to_string(),
            "Default priority for files without $priority (add, set)",
        ),
    );
    options.insert(
        0,
        (
            "--merge, --no-merge".to_string(),
            "Join bare lookups; off unless given (add, set)",
        ),
    );

    let mut output = String::from("\n");
    output.push_str(&format!(
        "{} {}\n",
        "FilePath:".green().bold(),
        path.display()
    ));
    output.push_str(&format!("{} {}\n\n", "Usage:".green().bold(), USAGE));
    output.push_str(&render_section("Options:", &options));
    output.push('\n');
    output.push_str(&render_section("Commands:", &commands));
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }

    /// 重新从磁盘读一遍：`PathLayout` 建好之后不再看 `config.json`。
    fn reload(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn read(layout: &PathLayout) -> Value {
        let text = std::fs::read_to_string(layout.config_path()).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    fn domain_dir(root: &Path) -> PathBuf {
        let path = root.join("proj");
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn add_writes_a_plain_path_and_keeps_the_domain_out_of_merges() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());

        run(&words(&["add", "proj", dir.to_str().unwrap()]), &layout).unwrap();

        assert_eq!(
            read(&layout)["domains"]["proj"],
            Value::String(dir.to_string_lossy().into_owned())
        );
        // 字符串简写的含义就是「只给根」：不参与合并
        let reloaded = reload(temp.path());
        let parsed = reloaded.domains().get("proj").unwrap();
        assert!(!parsed.merge);
        assert_eq!(parsed.priority, 0);
    }

    #[test]
    fn add_writes_the_object_form_when_merging_or_setting_a_priority() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());

        run(
            &words(&["add", "proj", dir.to_str().unwrap(), "--merge"]),
            &layout,
        )
        .unwrap();

        let entry = read(&layout)["domains"]["proj"].clone();
        assert_eq!(entry["merge"], Value::Bool(true));
        assert_eq!(
            entry["path"],
            Value::String(dir.to_string_lossy().into_owned())
        );

        run(
            &words(&["add", "dot", dir.to_str().unwrap(), "--priority", "5"]),
            &layout,
        )
        .unwrap();

        let entry = read(&layout)["domains"]["dot"].clone();
        assert_eq!(entry["priority"], Value::from(5));
        // 没写 merge 就是假
        assert!(entry.get("merge").is_none(), "{entry:?}");
        assert!(!reload(temp.path()).domains().get("dot").unwrap().merge);
    }

    #[test]
    fn set_keeps_merge_and_priority_unless_told_otherwise() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let other = temp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let layout = layout(temp.path());

        run(
            &words(&[
                "add",
                "proj",
                dir.to_str().unwrap(),
                "--merge",
                "--priority",
                "3",
            ]),
            &layout,
        )
        .unwrap();
        run(&words(&["set", "proj", other.to_str().unwrap()]), &layout).unwrap();

        let entry = read(&layout)["domains"]["proj"].clone();
        assert_eq!(
            entry["path"],
            Value::String(other.to_string_lossy().into_owned())
        );
        assert_eq!(entry["merge"], Value::Bool(true));
        assert_eq!(entry["priority"], Value::from(3));
    }

    #[test]
    fn flips_the_priority_on_its_own() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());

        run(&words(&["add", "proj", dir.to_str().unwrap()]), &layout).unwrap();
        run(
            &words(&["set", "proj", dir.to_str().unwrap(), "--priority", "-2"]),
            &layout,
        )
        .unwrap();

        assert_eq!(
            read(&layout)["domains"]["proj"]["priority"],
            Value::from(-2)
        );
    }

    #[test]
    fn rejects_a_malformed_priority() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());

        let error = run(
            &words(&["add", "proj", dir.to_str().unwrap(), "--priority", "high"]),
            &layout,
        )
        .unwrap_err();
        assert!(error.contains("Invalid priority"), "{error}");

        let missing = run(
            &words(&["add", "proj", dir.to_str().unwrap(), "--priority"]),
            &layout,
        )
        .unwrap_err();
        assert!(missing.contains("needs a number"), "{missing}");
    }

    #[test]
    fn remove_drops_the_whole_key_when_empty() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());

        run(&words(&["add", "proj", dir.to_str().unwrap()]), &layout).unwrap();
        run(&words(&["remove", "proj"]), &layout).unwrap();

        assert!(
            read(&layout).get(DOMAINS_KEY).is_none(),
            "{:?}",
            read(&layout)
        );
    }

    #[test]
    fn rejects_duplicates_bad_names_and_missing_directories() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());
        let root = dir.to_str().unwrap().to_string();

        run(&words(&["add", "proj", &root]), &layout).unwrap();

        let duplicate = run(&words(&["add", "proj", &root]), &layout).unwrap_err();
        assert!(duplicate.contains("already registered"), "{duplicate}");

        let bad = run(&words(&["add", "Proj", &root]), &layout).unwrap_err();
        assert!(bad.contains("Invalid domain name"), "{bad}");

        let missing =
            run(&words(&["add", "gone", "/nonexistent/byk-domain"]), &layout).unwrap_err();
        assert!(missing.contains("Not a directory"), "{missing}");
    }

    #[test]
    fn the_default_domain_can_be_repointed_but_not_removed_or_unmerged() {
        let temp = tempfile::tempdir().unwrap();
        let dir = domain_dir(temp.path());
        let layout = layout(temp.path());

        let removed = run(&words(&["remove", DEFAULT_DOMAIN]), &layout).unwrap_err();
        assert!(
            removed.contains("Cannot remove the default domain"),
            "{removed}"
        );

        let unmerged = run(
            &words(&["set", DEFAULT_DOMAIN, dir.to_str().unwrap(), "--no-merge"]),
            &layout,
        )
        .unwrap_err();
        assert!(unmerged.contains("always joins bare lookups"), "{unmerged}");

        run(
            &words(&["set", DEFAULT_DOMAIN, dir.to_str().unwrap()]),
            &layout,
        )
        .unwrap();
        // 默认域写进配置时总带 `merge: true`，读起来不会像是退出了合并
        let entry = read(&layout)["domains"][DEFAULT_DOMAIN].clone();
        assert_eq!(entry["merge"], Value::Bool(true));
        assert_eq!(
            entry["path"],
            Value::String(dir.to_string_lossy().into_owned())
        );

        let reloaded = reload(temp.path());
        assert!(reloaded.domains().get(DEFAULT_DOMAIN).unwrap().merge);
        assert_eq!(reloaded.domains().root(DEFAULT_DOMAIN), Some(dir.as_path()));
    }
}
