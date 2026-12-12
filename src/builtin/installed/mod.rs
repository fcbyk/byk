//! `byk -c add` / `byk -c remove`：往别名域加一个别名，再按账本删掉它。
//!
//! `add` 有两条路：装一个 tap 别名文件（自动命名 + `clone --tap` + `deps install` +
//! 记账），或把脚本写成 `scripts_<key>.byk.json`（`--scripts`）。`remove` 只认账本，
//! 查账 + `destroy`（连带清依赖）+ 清账本。账本是「是否由 add 产生」的唯一权威——
//! alias 里手工建的文件、别的来源的文件，账本没有就一律不碰。

mod add;
mod ledger;
mod remove;
/// 脚本 → 别名文件的解析。`file --tap` 读到的脚本条目也要走同一套。
pub(crate) mod script;

use colored::Colorize;

use crate::builtin::file::spec::{HELP_FLAGS, is_help_flag};
use crate::model::PathLayout;
use crate::output::table;
use crate::utils::display::get_display_width;
use crate::utils::io::write_stdout;

const ADD_USAGE: &str = "byk -c add [--scripts] <source>";

const REMOVE_USAGE: &str = "byk -c remove [OPTIONS] <target>";

/// `add` 的脚本模式；`add <source>` 保持 tap 语义。
const SCRIPTS_FLAG: &str = "--scripts";

pub(crate) fn add(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((first, rest)) = args.split_first() else {
        return list(layout);
    };
    if is_help_flag(first) {
        return no_extra(rest).and_then(|()| write_stdout(add_page(layout).as_bytes()));
    }
    if first == SCRIPTS_FLAG {
        return match rest {
            [source] if !source.starts_with('-') => script::run(source, layout),
            [] => Err(format!(
                "{SCRIPTS_FLAG} requires a script\nHint: e.g. `byk -c add {SCRIPTS_FLAG} ./tool.py`"
            )),
            [extra, ..] if extra.starts_with('-') => Err(format!("Unknown option: {extra}")),
            _ => Err(one_argument(
                "add --scripts",
                "script",
                "`byk -c add --scripts ./tool.py`",
            )),
        };
    }
    if !rest.is_empty() {
        return Err(one_argument("add", "source", "`byk -c add aaa/bb/hello`"));
    }
    if first.starts_with('-') {
        return Err(format!("Unknown option: {}", first));
    }

    add::run(first, layout)
}

pub(crate) fn remove(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let Some((target, rest)) = args.split_first() else {
        return list(layout);
    };
    if is_help_flag(target) {
        return no_extra(rest).and_then(|()| write_stdout(remove_page(layout).as_bytes()));
    }
    if !rest.is_empty() {
        return Err(one_argument(
            "remove",
            "target",
            "`byk -c remove aaa/bb/hello`",
        ));
    }
    if target.starts_with('-') {
        return Err(format!("Unknown option: {}", target));
    }

    remove::run(target, layout)
}

fn no_extra(rest: &[String]) -> Result<(), String> {
    if rest.is_empty() {
        Ok(())
    } else {
        Err("help takes no arguments".to_string())
    }
}

fn one_argument(command: &str, what: &str, example: &str) -> String {
    format!("{command} takes one {what}\nHint: e.g. {example}")
}
/// 不带参数的那一页：`add` 与 `remove` 都列出账本里现在有什么。
fn list(layout: &PathLayout) -> Result<(), String> {
    let object = ledger::read(&layout.add_ledger_path())?;
    write_stdout(render_list(&ledger::entries(&object), layout).as_bytes())
}

fn render_list(entries: &[(String, String)], layout: &PathLayout) -> String {
    let mut output = String::from("\n");
    output.push_str(&format!(
        "{} {}\n",
        "Alias:".green().bold(),
        layout.alias_dir().display()
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        "Ledger:".green().bold(),
        layout.add_ledger_path().display()
    ));

    if entries.is_empty() {
        output.push_str(&format!(
            "  Nothing installed by add\n  {}\n",
            "Hint: install one with `byk -c add aaa/bb/hello`".dimmed()
        ));
        return output;
    }

    let source_width = column_width(entries.iter().map(|(triple, _)| triple.as_str()), "source");
    let file_width = column_width(entries.iter().map(|(_, stem)| stem.as_str()), "file");

    output.push_str(
        &format!(
            "  {}  {}  {}\n",
            pad("source", source_width),
            pad("file", file_width),
            "state"
        )
        .dimmed()
        .to_string(),
    );

    for (triple, stem) in entries {
        let state = match layout
            .alias_dir()
            .join(format!("{stem}.byk.json"))
            .is_file()
        {
            true => "ok".green(),
            false => "missing".yellow(),
        };
        output.push_str(&format!(
            "  {}  {}  {}\n",
            pad(triple, source_width).cyan().bold(),
            pad(stem, file_width),
            state
        ));
    }
    output
}

fn add_page(layout: &PathLayout) -> String {
    let sources = vec![
        (
            "<user>/<repo>[@<ref>]/<key>".to_string(),
            "Local tap index first, then the repository's remote byk.tap.json",
        ),
        (
            "<user>/<repo>[@<ref>]#<key>".to_string(),
            "Same, with `#` before the key when the ref contains `/`",
        ),
        (
            "<key>".to_string(),
            "One key found in exactly one local tap index",
        ),
    ];

    let mut output = page_header(
        "Add an alias to the alias domain: a tap file, or a script with --scripts",
        layout,
        ADD_USAGE,
    );
    output.push_str(&table::section("Sources:", &sources));
    output.push('\n');
    output.push_str(&table::section("Options:", &add_options()));
    output.push('\n');
    output
}

fn remove_page(layout: &PathLayout) -> String {
    let targets = vec![
        (
            "<user>/<repo>/<key>".to_string(),
            "The exact entry in the add ledger",
        ),
        (
            "scripts/<key>".to_string(),
            "A script installed with `add --scripts`",
        ),
        (
            "<key>".to_string(),
            "One installed key; ambiguous names report the full form",
        ),
    ];

    let mut output = page_header(
        "Remove an alias file installed by `byk -c add`",
        layout,
        REMOVE_USAGE,
    );
    output.push_str(&table::section("Targets:", &targets));
    output.push('\n');
    output.push_str(&table::section("Options:", &help_options()));
    output.push('\n');
    output
}

fn page_header(description: &str, layout: &PathLayout, usage: &str) -> String {
    let mut output = String::from("\n");
    output.push_str(description);
    output.push_str("\n\n");
    output.push_str(&format!(
        "{} {}\n",
        "Alias:".green().bold(),
        layout.alias_dir().display()
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        "Ledger:".green().bold(),
        layout.add_ledger_path().display()
    ));
    output.push_str(&format!("{} {}\n\n", "Usage:".green().bold(), usage));
    output
}

fn add_options() -> Vec<(String, &'static str)> {
    vec![
        (
            "--scripts <source>".to_string(),
            "Turn a .py/.js script into a scripts_<key>.byk.json alias, dependencies included",
        ),
        ("--help, -h".to_string(), "Show this help"),
    ]
}

fn help_options() -> Vec<(String, &'static str)> {
    vec![("--help, -h".to_string(), "Show this help")]
}

fn column_width<'a>(values: impl Iterator<Item = &'a str>, header: &str) -> usize {
    values
        .map(get_display_width)
        .max()
        .unwrap_or(0)
        .max(get_display_width(header))
}

fn pad(text: &str, width: usize) -> String {
    format!(
        "{}{}",
        text,
        " ".repeat(width.saturating_sub(get_display_width(text)))
    )
}

/// 补全说明：两个命令的候选只有帮助开关，`add` 多一个 `--scripts`。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        SCRIPTS_FLAG => Some("Add a script as an alias"),
        _ => HELP_FLAGS.contains(&candidate).then_some("Print help"),
    }
}

/// 补全候选：`add` 的来源在远端，补不出来；`remove` 补账本里的三元组。
///
/// 返回 `Some(..)` 就表示这些词归本命令解释，调用方不再按别名补全。
pub(crate) fn complete(
    command: &str,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Option<Vec<String>> {
    if partial.starts_with('-') {
        let flags: &[&str] = match command {
            "add" => &[SCRIPTS_FLAG, "--help", "-h"],
            _ => &HELP_FLAGS,
        };
        return Some(
            flags
                .iter()
                .filter(|flag| flag.starts_with(partial))
                .map(|flag| (*flag).to_string())
                .collect(),
        );
    }
    if !args.is_empty() {
        return Some(Vec::new());
    }

    match command {
        "add" => Some(Vec::new()),
        "remove" => Some(installed_triples(partial, layout)),
        _ => None,
    }
}

/// 账本读不出来就当空的：补全不该为一个坏文件报错。
fn installed_triples(partial: &str, layout: &PathLayout) -> Vec<String> {
    let Ok(object) = ledger::read(&layout.add_ledger_path()) else {
        return Vec::new();
    };
    object
        .keys()
        .filter(|triple| triple.starts_with(partial))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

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

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn the_empty_list_points_at_add() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = strip_ansi(&render_list(&[], &layout));

        assert!(text.contains("Nothing installed by add"), "{text}");
        assert!(text.contains("byk -c add aaa/bb/hello"), "{text}");
    }

    #[test]
    fn the_list_marks_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        fs::create_dir_all(layout.alias_dir()).unwrap();
        fs::write(layout.alias_dir().join("aaa_bb_hello.byk.json"), "{}").unwrap();
        let entries = vec![
            ("aaa/bb/hello".to_string(), "aaa_bb_hello".to_string()),
            ("ccc/dd/gone".to_string(), "ccc_dd_gone".to_string()),
        ];

        let text = strip_ansi(&render_list(&entries, &layout));

        assert!(text.contains("aaa/bb/hello"), "{text}");
        assert!(text.contains("ok"), "{text}");
        assert!(text.contains("missing"), "{text}");
    }

    #[test]
    fn add_takes_exactly_one_source() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            add(&words(&["a", "b"]), &layout).unwrap_err(),
            "add takes one source\nHint: e.g. `byk -c add aaa/bb/hello`"
        );
        assert_eq!(
            add(&words(&["--tap"]), &layout).unwrap_err(),
            "Unknown option: --tap"
        );
        assert_eq!(
            add(&words(&["-h", "x"]), &layout).unwrap_err(),
            "help takes no arguments"
        );
    }

    #[test]
    fn scripts_mode_takes_exactly_one_script() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            add(&words(&["--scripts"]), &layout).unwrap_err(),
            "--scripts requires a script\nHint: e.g. `byk -c add --scripts ./tool.py`"
        );
        assert_eq!(
            add(&words(&["--scripts", "a.py", "b.py"]), &layout).unwrap_err(),
            "add --scripts takes one script\nHint: e.g. `byk -c add --scripts ./tool.py`"
        );
        assert_eq!(
            add(&words(&["--scripts", "--bad"]), &layout).unwrap_err(),
            "Unknown option: --bad"
        );
    }

    #[test]
    fn remove_takes_exactly_one_target() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            remove(&words(&["a", "b"]), &layout).unwrap_err(),
            "remove takes one target\nHint: e.g. `byk -c remove aaa/bb/hello`"
        );
    }

    #[test]
    fn help_pages_name_the_ledger_and_the_source_forms() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let add = strip_ansi(&add_page(&layout));
        assert!(add.contains(ADD_USAGE), "{add}");
        assert!(add.contains("Ledger: "), "{add}");
        assert!(add.contains("<user>/<repo>[@<ref>]/<key>"), "{add}");
        assert!(add.contains("--scripts <source>"), "{add}");

        let remove = strip_ansi(&remove_page(&layout));
        assert!(remove.contains(REMOVE_USAGE), "{remove}");
        assert!(remove.contains("<user>/<repo>/<key>"), "{remove}");
        assert!(remove.contains("scripts/<key>"), "{remove}");
    }

    #[test]
    fn completion_offers_the_ledger_entries_for_remove() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let mut object = serde_json::Map::new();
        object.insert(
            "aaa/bb/hello".to_string(),
            serde_json::json!("aaa_bb_hello"),
        );
        crate::utils::json::write_object(&layout.add_ledger_path(), &object).unwrap();

        assert_eq!(
            complete("remove", &[], "aaa", &layout),
            Some(vec!["aaa/bb/hello".to_string()])
        );
        assert_eq!(complete("remove", &[], "ccc", &layout), Some(Vec::new()));
        assert_eq!(complete("add", &[], "", &layout), Some(Vec::new()));
        assert_eq!(
            complete("add", &[], "-", &layout),
            Some(vec![
                "--scripts".to_string(),
                "--help".to_string(),
                "-h".to_string()
            ])
        );
        assert_eq!(
            complete("remove", &[], "-", &layout),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
    }

    #[test]
    fn describe_knows_the_help_flags_and_scripts() {
        assert_eq!(describe("--help"), Some("Print help"));
        assert_eq!(describe("--scripts"), Some("Add a script as an alias"));
        assert_eq!(describe("aaa/bb/hello"), None);
    }
}
