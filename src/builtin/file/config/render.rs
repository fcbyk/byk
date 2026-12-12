//! `byk -c file config` 的输出：一屏设置、domains 表、JSON 与帮助页。

use std::path::Path;

use colored::Colorize;
use serde_json::{Map, Value};

use super::VERBS;
use crate::model::config::schema::{self, Target};
use crate::model::{Config, DEFAULT_DOMAIN, PathLayout, Scope};
use crate::output::help::{VerbInfo, help_options};
use crate::output::table;
use crate::utils::display::get_display_width;

const BASE: &str = "byk -c file config";

const USAGE: &str = "byk -c file config [OPTIONS] [COMMAND] [ARGS]...";

/// 裸调用与 `list` 的一屏：设置在前，域表在后。
pub(crate) fn table(config: &Config, layout: &PathLayout) -> String {
    let mut output = String::from("\n");
    output.push_str(&format!(
        "{} {}\n\n",
        "FilePath:".green().bold(),
        config.path().display()
    ));

    let settings: Vec<(String, Target, crate::model::config::Shown)> = schema::leaves()
        .into_iter()
        .filter_map(|(path, target)| {
            config
                .shown(&target, layout.domains())
                .ok()
                .map(|shown| (path, target, shown))
        })
        .collect();

    let key_width = settings
        .iter()
        .map(|(path, _, _)| get_display_width(path))
        .max()
        .unwrap_or(0);
    let label_width = settings
        .iter()
        .map(|(_, _, shown)| get_display_width(&label(shown)))
        .max()
        .unwrap_or(0);

    for (path, _, shown) in &settings {
        let key_padding = " ".repeat(key_width - get_display_width(path));
        let shown_text = if shown.is_default {
            format!("{}{}", shown.value, " (default)".dimmed())
        } else {
            shown.value.clone()
        };
        let label_padding = " ".repeat(label_width - get_display_width(&label(shown)));
        output.push_str(&format!(
            "  {}{}  {}{}  {}\n",
            path.cyan().bold(),
            key_padding,
            shown_text,
            label_padding,
            schema::describe(path).unwrap_or("")
        ));
    }

    output.push('\n');
    output.push_str(&format!("{}\n", "domains".green().bold()));

    let mut rows: Vec<(String, String, String)> = layout
        .domains()
        .iter()
        .map(|domain| {
            let files =
                crate::resolve::list_alias_files(&domain.root, &Scope::Named(domain.name.clone()))
                    .len();
            (
                domain.name.clone(),
                format!("{}  {} {}", domain.root.display(), files, files_noun(files)),
                note_for(&domain.name, domain.merge),
            )
        })
        .collect();
    rows.sort_by(|left, right| left.0.cmp(&right.0));

    let name_width = rows
        .iter()
        .map(|(name, _, _)| get_display_width(name))
        .max()
        .unwrap_or(0);
    let line_width = rows
        .iter()
        .map(|(_, line, _)| get_display_width(line))
        .max()
        .unwrap_or(0);

    for (name, line, note) in &rows {
        output.push_str(&format!(
            "  {}{}  {}",
            name.cyan().bold(),
            " ".repeat(name_width - get_display_width(name)),
            line
        ));
        if !note.is_empty() {
            output.push_str(&format!(
                "{}{}",
                " ".repeat(line_width - get_display_width(line)),
                format!("  {note}").dimmed()
            ));
        }
        output.push('\n');
    }

    output
}

/// 有效值，默认值已填好；键的形状与文件一致，脚本不必再揣摩缺省。
pub(crate) fn json(config: &Config, layout: &PathLayout) -> Result<String, String> {
    let mut root = Map::new();
    for (path, target) in schema::leaves() {
        let shown = config.shown(&target, layout.domains())?;
        nest(&mut root, &path, shown.json);
    }

    let mut domains = Map::new();
    for domain in layout.domains().iter() {
        domains.insert(
            domain.name.clone(),
            serde_json::json!({
                "path": domain.root.to_string_lossy(),
                "merge": domain.merge,
            }),
        );
    }
    root.insert("domains".to_string(), Value::Object(domains));

    let mut text = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to render settings: {e}"))?;
    text.push('\n');
    Ok(text)
}

pub(crate) fn help(path: &Path) -> String {
    let commands: Vec<(String, &'static str)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description))
        .collect();

    let mut output = String::from("\n");
    output.push_str(&format!(
        "{} {}\n",
        "FilePath:".green().bold(),
        path.display()
    ));
    output.push_str(&format!("{} {}\n\n", "Usage:".green().bold(), USAGE));
    output.push_str(&table::section("Options:", &help_options()));
    output.push('\n');
    output.push_str(&table::section("Commands:", &commands));
    output.push('\n');
    // 帮助页不再列 `domain@<name>` 占位行，注册写法在这里兜住。
    output.push_str(&format!(
        "{}\n",
        "Hint: register a domain with `set --new domains.<name>.path <path>`".dimmed()
    ));
    output.push('\n');
    output
}

/// 单个动词的帮助页：描述、设置文件路径、Usage 与这个动词自己的选项。
pub(crate) fn verb_help(info: &VerbInfo, path: &Path) -> String {
    let mut output = String::from("\n");
    output.push_str(info.description);
    output.push_str("\n\n");
    output.push_str(&format!(
        "{} {}\n",
        "FilePath:".green().bold(),
        path.display()
    ));
    output.push_str(&format!(
        "{} {}\n\n",
        "Usage:".green().bold(),
        info.usage_line(BASE)
    ));
    output.push_str(&table::section("Options:", &options_for(info.name)));
    output.push('\n');
    output
}

/// 每个动词自己的选项，帮助页与补全共用。
pub(crate) fn options_for(verb: &str) -> Vec<(String, &'static str)> {
    let mut options = help_options();
    match verb {
        "list" => options.insert(
            0,
            ("--json".to_string(), "Print effective settings as JSON"),
        ),
        "set" => options.insert(
            0,
            (
                "--new".to_string(),
                "Register a domain that does not exist yet",
            ),
        ),
        _ => {}
    }
    options
}

fn label(shown: &crate::model::config::Shown) -> String {
    if shown.is_default {
        format!("{} (default)", shown.value)
    } else {
        shown.value.clone()
    }
}

fn files_noun(files: usize) -> &'static str {
    if files == 1 { "file" } else { "files" }
}

fn note_for(name: &str, merge: bool) -> String {
    let mut parts = Vec::new();
    if name == DEFAULT_DOMAIN {
        parts.push("default domain (root changeable)".to_string());
    } else if !merge {
        parts.push("file-scoped calls only".to_string());
    }
    parts.join(", ")
}

/// 把 `net.github` 这样的地址还原成嵌套对象。
fn nest(object: &mut Map<String, Value>, path: &str, value: Value) {
    let segments: Vec<&str> = path.split('.').collect();
    let mut current = object;
    for (index, segment) in segments.iter().enumerate() {
        if index + 1 == segments.len() {
            current.insert((*segment).to_string(), value);
            return;
        }
        let entry = current
            .entry((*segment).to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(next) = entry.as_object_mut() else {
            return;
        };
        current = next;
    }
}
