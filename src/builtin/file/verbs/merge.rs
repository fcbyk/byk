//! `merge`：把另一个别名文件的顶层别名并入当前文件。
//!
//! 与 clone 的区别只在写回：clone 落成新文件，merge 改已存在的文件。浅合并，
//! 只搬顶层 key，同名跳过。来源的文件级继承属性下沉到节点，目标自己的继承属性
//! 则用显式默认值抵消，保证来源别名搬过来之后行为不变。

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::builtin::file::io::edit;
use crate::builtin::file::source::Origin;
use crate::builtin::file::verbs::clone;
use crate::builtin::file::verbs::source_load::{self, SourceArg};
use crate::model::{Mode, PathLayout, Scope, build_file_key};
use crate::resolve::{
    FILE_DIR_VAR, VarTable, describe_issue, expand_with, parse_paths, parse_private,
};
use crate::utils::path::dir_of;

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(), String> {
    let source = parse_args(args)?;
    let key = build_file_key(stem, scope);
    let hint = Some(format!("Hint: run `byk {} init`", key));
    let (path, mut root) = edit::load_object(scope, stem, layout, hint, "merge")?;

    let loaded = source_load::load(&source, layout)?;
    let prepared = clone::prepare(&loaded.data, &loaded.origin)
        .map_err(|err| err.replace("Nothing to clone:", "Nothing to merge:"))?;
    let mut source_root: Value = serde_json::from_slice(&prepared.body)
        .map_err(|e| format!("Failed to parse source {}: {e}", loaded.label))?;

    let source_dir = match &loaded.origin {
        Origin::File(path) => Some(dir_of(path)),
        Origin::Url(_) => None,
    };
    for issue in expand_with(
        &mut source_root,
        &source_vars(layout, source_dir.as_deref()),
    ) {
        eprintln!("Warning: {}: {}", loaded.label, describe_issue(&issue));
    }

    let ctx = Ctx {
        target_path: path.clone(),
        source_label: loaded.label.clone(),
        source_dir,
        stripped: prepared.skipped,
    };

    let outcome = merge_document(&mut root, &source_root, &ctx)?;
    if outcome.changed {
        edit::store_object(&path, &root)?;
    }
    report(&ctx, &outcome);
    Ok(())
}

fn parse_args(args: &[String]) -> Result<SourceArg, String> {
    let mut source: Option<SourceArg> = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "-t" || arg == "--tap" {
            let spec = rest
                .next()
                .ok_or_else(|| format!("Option {} requires a value", arg))?;
            take_source(&mut source, SourceArg::Tap(spec.clone()))?;
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            return Err(format!("Unknown option: {}", arg));
        }
        take_source(&mut source, SourceArg::Raw(arg.clone()))?;
    }
    source.ok_or_else(|| "merge requires a source".to_string())
}

fn take_source(slot: &mut Option<SourceArg>, next: SourceArg) -> Result<(), String> {
    if slot.is_some() {
        return Err("merge takes exactly one source".to_string());
    }
    *slot = Some(next);
    Ok(())
}

/// 合并时只展开来源自己的 `$var` 与 `file_dir`；`work_dir` 保持符号，
/// 表示未来调用目录。
fn source_vars(layout: &PathLayout, source_dir: Option<&str>) -> VarTable {
    let mut vars = VarTable::new();
    vars.insert(
        "byk_dir".to_string(),
        layout.root_dir.to_string_lossy().into_owned(),
    );
    if let Some(dir) = source_dir {
        vars.insert(FILE_DIR_VAR.to_string(), dir.to_string());
    }
    vars
}

struct Ctx {
    target_path: PathBuf,
    source_label: String,
    /// 本地来源的目录：相对 `$cwd` / `$paths` 要按它绝对化；远程为 `None`。
    source_dir: Option<String>,
    stripped: usize,
}

#[derive(Debug, Default)]
struct Outcome {
    changed: bool,
    added_aliases: usize,
    skipped_aliases: Vec<String>,
    relative_paths_left: bool,
}

/// 把已展开变量、已剔除 `$clone: false` 的来源并入目标根对象。
fn merge_document(root: &mut Value, source: &Value, ctx: &Ctx) -> Result<Outcome, String> {
    let target = root
        .as_object_mut()
        .ok_or_else(|| "Not an alias file".to_string())?;
    let source = source
        .as_object()
        .ok_or_else(|| format!("Source must be a JSON object: {}", ctx.source_label))?;

    let source_level = Level::of(source);
    let target_level = Level::of(target);
    let sinks = sinks_for(&source_level, &target_level);

    let mut outcome = Outcome::default();

    for (key, value) in source {
        if key.starts_with('$') {
            continue;
        }
        if target.contains_key(key) {
            outcome.skipped_aliases.push(key.clone());
            continue;
        }

        let mut value = value.clone();
        apply_sinks(&mut value, &sinks);
        absolutize_relative(
            &mut value,
            ctx.source_dir.as_deref(),
            &mut outcome.relative_paths_left,
        );
        target.insert(key.clone(), value);
        outcome.added_aliases += 1;
    }

    outcome.changed = outcome.added_aliases > 0;
    Ok(outcome)
}

/// 目标与来源各自有效的文件级继承值。
struct Level {
    cwd: Option<String>,
    mode: Mode,
    private: bool,
    paths: Vec<String>,
}

impl Level {
    fn of(object: &Map<String, Value>) -> Self {
        Self {
            cwd: object
                .get("$cwd")
                .and_then(Value::as_str)
                .map(str::to_string),
            mode: object
                .get("$mode")
                .map(Mode::from_json)
                .unwrap_or(Mode::Normal),
            private: object.get("$private").map(parse_private).unwrap_or(false),
            paths: object
                .get("$paths")
                .and_then(parse_paths)
                .unwrap_or_default(),
        }
    }
}

/// `$cwd` / `$mode` / `$paths` / `$private` 的下沉值。
///
/// 任一方声明过就写：来源有的写来源值，来源缺的用显式默认值抵消目标自己的继承，
/// 否则别名搬过来后会跟着目标文件的行为走。
fn sinks_for(source: &Level, target: &Level) -> Vec<(&'static str, Value)> {
    let mut sinks = Vec::new();

    match &source.cwd {
        Some(cwd) => sinks.push(("$cwd", Value::String(cwd.clone()))),
        None if target.cwd.is_some() => {
            sinks.push(("$cwd", Value::String("${work_dir}".to_string())));
        }
        None => {}
    }

    if source.mode != target.mode {
        sinks.push(("$mode", Value::String(source.mode.as_str().to_string())));
    }

    if !source.paths.is_empty() {
        sinks.push((
            "$paths",
            Value::Array(source.paths.iter().cloned().map(Value::String).collect()),
        ));
    } else if !target.paths.is_empty() {
        sinks.push(("$paths", Value::Array(Vec::new())));
    }

    if source.private != target.private {
        sinks.push(("$private", Value::Bool(source.private)));
    }

    sinks
}

/// 字符串别名转成对象形式；节点自己写过的属性不覆盖。
fn apply_sinks(value: &mut Value, sinks: &[(&'static str, Value)]) {
    if sinks.is_empty() {
        return;
    }
    match value {
        Value::String(cmd) => {
            let cmd = std::mem::take(cmd);
            let mut object = Map::new();
            object.insert("$cmd".to_string(), Value::String(cmd));
            for (key, sink) in sinks {
                object.insert((*key).to_string(), sink.clone());
            }
            *value = Value::Object(object);
        }
        Value::Object(inner) => {
            for (key, sink) in sinks {
                inner
                    .entry((*key).to_string())
                    .or_insert_with(|| sink.clone());
            }
        }
        _ => {}
    }
}

/// 递归把 `$cwd` / `$paths` 里的相对值按来源目录绝对化。
///
/// `~` 与仍带 `${...}` 的值保持原样：前者交给执行期展开，后者本身就表示动态目录。
fn absolutize_relative(value: &mut Value, dir: Option<&str>, relative_left: &mut bool) {
    match value {
        Value::Object(object) => {
            if let Some(Value::String(cwd)) = object.get_mut("$cwd") {
                absolutize_one(cwd, dir, relative_left);
            }
            if let Some(Value::Array(paths)) = object.get_mut("$paths") {
                for item in paths {
                    if let Value::String(path) = item {
                        absolutize_one(path, dir, relative_left);
                    }
                }
            }
            for (key, child) in object.iter_mut() {
                if key != "$cwd" && key != "$paths" {
                    absolutize_relative(child, dir, relative_left);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                absolutize_relative(item, dir, relative_left);
            }
        }
        _ => {}
    }
}

fn absolutize_one(raw: &mut String, dir: Option<&str>, relative_left: &mut bool) {
    if raw.is_empty() || raw.contains("${") || raw.starts_with('~') {
        return;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return;
    }
    match dir {
        Some(dir) => {
            // 去掉开头的 `./`，避免写出 `/dir/./bin` 这种看着别扭的字面量；
            // `..` 交给执行期的路径解析，不做词法折叠。
            let rel = path.strip_prefix(".").unwrap_or(path);
            *raw = Path::new(dir).join(rel).to_string_lossy().into_owned();
        }
        None => *relative_left = true,
    }
}

fn report(ctx: &Ctx, outcome: &Outcome) {
    if !outcome.changed {
        eprintln!(
            "Nothing to merge: every alias already exists in {}",
            ctx.target_path.display()
        );
        return;
    }

    eprintln!(
        "Merged {} into {}",
        ctx.source_label,
        ctx.target_path.display()
    );
    if ctx.stripped > 0 {
        eprintln!(
            "Skipped {} {} marked $clone: false",
            ctx.stripped,
            plural(ctx.stripped, "alias", "aliases")
        );
    }
    if outcome.added_aliases > 0 {
        eprintln!(
            "Added {} {}",
            outcome.added_aliases,
            plural(outcome.added_aliases, "alias", "aliases")
        );
    }
    if !outcome.skipped_aliases.is_empty() {
        eprintln!(
            "Skipped {} existing {}: {}",
            outcome.skipped_aliases.len(),
            plural(outcome.skipped_aliases.len(), "alias", "aliases"),
            outcome.skipped_aliases.join(", ")
        );
    }
    if outcome.relative_paths_left {
        eprintln!(
            "Warning: {}: relative $cwd / $paths now resolve against {}",
            ctx.source_label,
            ctx.target_path.display()
        );
    }
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::file::verbs::clone::prepare;
    use serde_json::json;
    use std::fs;

    fn ctx(root: &Path, source_dir: Option<&str>) -> Ctx {
        let target = root.join("ops.byk.json");
        Ctx {
            target_path: target,
            source_label: "src".to_string(),
            source_dir: source_dir.map(str::to_string),
            stripped: 0,
        }
    }

    fn merge(target: Value, source: Value, ctx: &Ctx) -> Result<(Value, Outcome), String> {
        let mut target = target;
        let outcome = merge_document(&mut target, &source, ctx)?;
        Ok((target, outcome))
    }

    #[test]
    fn copies_top_level_aliases_and_skips_existing_keys() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, outcome) = merge(
            json!({"keep": "echo keep"}),
            json!({"keep": "echo source", "new": "echo new"}),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["keep"], "echo keep");
        assert_eq!(target["new"], "echo new");
        assert_eq!(outcome.added_aliases, 1);
        assert_eq!(outcome.skipped_aliases, vec!["keep"]);
    }

    #[test]
    fn sinks_file_level_properties_into_string_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        let source_dir = temp.path().join("src");
        let ctx = ctx(temp.path(), Some(source_dir.to_str().unwrap()));

        let (target, _) = merge(
            json!({}),
            json!({
                "$cwd": project.to_string_lossy().to_string(),
                "$mode": "silent",
                "$private": true,
                "$paths": ["./bin"],
                "build": "cargo build"
            }),
            &ctx,
        )
        .unwrap();

        assert_eq!(
            target["build"],
            json!({
                "$cmd": "cargo build",
                "$cwd": project.to_string_lossy().to_string(),
                "$mode": "silent",
                "$private": true,
                "$paths": [source_dir.join("bin").to_string_lossy().to_string()]
            })
        );
    }

    #[test]
    fn neutralizes_target_inheritance_the_source_does_not_have() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, _) = merge(
            json!({
                "$cwd": "/app",
                "$mode": "silent",
                "$paths": ["./bin"],
                "$private": true
            }),
            json!({"run": "echo run"}),
            &ctx,
        )
        .unwrap();

        assert_eq!(
            target["run"],
            json!({
                "$cmd": "echo run",
                "$cwd": "${work_dir}",
                "$mode": "normal",
                "$paths": [],
                "$private": false
            })
        );
    }

    #[test]
    fn keeps_node_level_properties_over_the_sunk_values() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, _) = merge(
            json!({}),
            json!({
                "$cwd": "/src",
                "run": {"$cmd": "echo run", "$cwd": "/own", "$paths": []}
            }),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["run"]["$cwd"], "/own");
        assert_eq!(target["run"]["$paths"], json!([]));
    }

    #[test]
    fn absolutizes_relative_cwd_and_paths_on_every_node() {
        let temp = tempfile::tempdir().unwrap();
        let source_dir = temp.path().join("src");
        let ctx = ctx(temp.path(), Some(source_dir.to_str().unwrap()));

        let (target, _) = merge(
            json!({}),
            json!({
                "run": {"$cmd": "x", "$cwd": "./sub", "$paths": ["~/bin", "${work_dir}/t"]},
                "group": {"$paths": ["./g"], "a": "echo a"}
            }),
            &ctx,
        )
        .unwrap();

        assert_eq!(
            target["run"]["$cwd"],
            json!(source_dir.join("sub").to_string_lossy().to_string())
        );
        assert_eq!(target["run"]["$paths"], json!(["~/bin", "${work_dir}/t"]));
        assert_eq!(
            target["group"]["$paths"],
            json!([source_dir.join("g").to_string_lossy().to_string()])
        );
    }

    #[test]
    fn remote_sources_keep_relative_paths_and_flag_them() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, outcome) = merge(
            json!({}),
            json!({"run": {"$cmd": "x", "$cwd": "./sub"}}),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["run"]["$cwd"], "./sub");
        assert!(outcome.relative_paths_left);
    }

    #[test]
    fn parsing_rejects_unknown_options_and_extra_sources() {
        let args = |values: &[&str]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>();

        assert_eq!(
            parse_args(&args(&[])).unwrap_err(),
            "merge requires a source"
        );
        assert_eq!(
            parse_args(&args(&["a", "b"])).unwrap_err(),
            "merge takes exactly one source"
        );
        assert!(matches!(
            parse_args(&args(&["--tap", "a/b/k"])).unwrap(),
            SourceArg::Tap(_)
        ));
    }

    #[test]
    fn prepared_source_is_loaded_with_clone_rules() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("src.byk.json");
        fs::write(
            &source,
            r#"{"keep": "echo keep", "mine": {"$cmd": "echo mine", "$clone": false}}"#,
        )
        .unwrap();

        let loaded =
            crate::builtin::file::source::load(&source.to_string_lossy(), &layout(temp.path()))
                .unwrap();
        let prepared = prepare(&loaded.data, &loaded.origin).unwrap();
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"keep": "echo keep"}));
        assert_eq!(prepared.skipped, 1);
    }

    fn layout(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }
}
