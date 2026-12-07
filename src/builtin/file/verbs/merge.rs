//! `merge`：把另一个别名文件的顶层别名并入当前文件。
//!
//! 与 clone 的区别只在写回：clone 落成新文件，merge 改已存在的文件。浅合并，
//! 只搬顶层 key，同名跳过。来源的文件级继承属性下沉到节点，目标自己的继承属性
//! 则用显式默认值抵消，保证来源别名搬过来之后行为不变。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::builtin::file::io::edit;
use crate::builtin::file::verbs::clone;
use crate::builtin::file::verbs::source_load::{self, SourceArg};
use crate::deps::apply::{npm_package_name, pip_package_name};
use crate::deps::types::PlannedAsset;
use crate::deps::{Declaration, Origin, check_conflicts, parse_deps, plan_entries};
use crate::model::{Mode, PathLayout, Scope, build_file_key};
use crate::resolve::{
    FILE_DIR_VAR, VarTable, deps_identity, describe_issue, expand_with, parse_paths, parse_private,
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
    let prepared = clone::prepare(&loaded.data, &loaded.origin, &layout.root_dir)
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

    let identity =
        deps_identity(&path).ok_or_else(|| format!("Not an alias file: {}", path.display()))?;
    let ctx = Ctx {
        deps_dir: identity.dir,
        key: identity.key,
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

/// 合并时只展开来源自己的 `$var` 与 `file_dir`；`work_dir` / `deps_dir` 保持符号，
/// 分别表示未来调用目录与目标文件的依赖目录。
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
    key: String,
    deps_dir: PathBuf,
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
    added_deps: usize,
    skipped_deps: usize,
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

    let additions = plan_deps(target, source, ctx)?;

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

    outcome.added_deps = additions.added();
    outcome.skipped_deps = additions.skipped;
    apply_deps(target, &additions);

    outcome.changed = outcome.added_aliases > 0 || outcome.added_deps > 0;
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

// ── $deps ───────────────────────────────────────────────────────────────

#[derive(Default)]
struct DepsAdditions {
    files: Vec<Value>,
    pip: Vec<String>,
    npm: Vec<String>,
    skipped: usize,
}

impl DepsAdditions {
    fn added(&self) -> usize {
        self.files.len() + self.pip.len() + self.npm.len()
    }

    fn is_empty(&self) -> bool {
        self.added() == 0
    }
}

fn plan_deps(
    target: &Map<String, Value>,
    source: &Map<String, Value>,
    ctx: &Ctx,
) -> Result<DepsAdditions, String> {
    let Some(source_deps_value) = source.get("$deps") else {
        return Ok(DepsAdditions::default());
    };
    let source_decl =
        parse_deps(source_deps_value).map_err(|e| format!("$deps in {}: {e}", ctx.source_label))?;
    let source_deps = source_deps_value
        .as_object()
        .ok_or_else(|| format!("$deps in {} must be an object", ctx.source_label))?;

    let mut target_decl = match target.get("$deps") {
        None => Declaration {
            doc_dir: None,
            files: Vec::new(),
            pip: Vec::new(),
            npm: Vec::new(),
        },
        Some(raw) => parse_deps(raw).map_err(|e| format!("The target's $deps is invalid: {e}"))?,
    };
    target_decl.doc_dir = ctx.target_path.parent().map(Path::to_path_buf);

    let target_plan = plan_entries(&target_decl, &ctx.deps_dir, &ctx.key)
        .map_err(|e| format!("The target's $deps is invalid: {e}"))?;
    let source_plan = plan_entries(&source_decl, &ctx.deps_dir, &ctx.key)
        .map_err(|e| format!("$deps in {}: {e}", ctx.source_label))?;

    let raw_files = source_deps
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let source_keys: HashSet<&str> = source
        .keys()
        .map(String::as_str)
        .filter(|key| !key.starts_with('$'))
        .collect();
    for entry in &source_decl.files {
        if let Some(owner) = &entry.owner
            && !source_keys.contains(owner.as_str())
        {
            return Err(format!(
                "$deps.files[{}] in {} has owner \"{owner}\", which is not a top-level key there\nHint: fix the owner or the alias key",
                entry.index, ctx.source_label
            ));
        }
    }

    let mut known: Vec<Reuse> = target_plan
        .iter()
        .map(|asset| {
            let owner = target_decl
                .files
                .get(asset.index)
                .and_then(|entry| entry.owner.clone());
            Reuse::of(asset, owner)
        })
        .collect();
    let mut accepted = Vec::new();
    let mut skipped = 0;
    for asset in &source_plan {
        let entry = source_decl.files.get(asset.index).ok_or_else(|| {
            format!(
                "$deps in {}: files[{}] is missing",
                ctx.source_label, asset.index
            )
        })?;

        // 已被目标占用的 key：整个单元（key + 它名下的资产）一起跳过。
        if let Some(owner) = &entry.owner
            && target.contains_key(owner)
        {
            skipped += 1;
            continue;
        }

        match known.iter().find(|item| item.dest == asset.dest) {
            Some(item) if item.same(asset) => match (&item.owner, &entry.owner) {
                (None, _) => skipped += 1,
                (Some(existing), Some(owner)) if existing == owner => skipped += 1,
                (Some(existing), Some(owner)) => {
                    return Err(format!(
                        "$deps.files[{}] in {} duplicates \"{}\" owned by \"{existing}\", but its owner is \"{owner}\"\nHint: drop one of the owners",
                        asset.index, ctx.source_label, asset.label
                    ));
                }
                (Some(existing), None) => {
                    eprintln!(
                        "Warning: $deps.files[{}] in {} duplicates \"{}\" owned by \"{existing}\"; the existing entry keeps its owner",
                        asset.index, ctx.source_label, asset.label
                    );
                    skipped += 1;
                }
            },
            Some(_) => {
                return Err(format!(
                    "$deps.files[{}] in {} lands on \"{}\", which the target already uses for a different asset\nHint: give it a different \"to\" or \"name\"",
                    asset.index, ctx.source_label, asset.label
                ));
            }
            None => {
                known.push(Reuse::of(asset, entry.owner.clone()));
                accepted.push(asset.index);
            }
        }
    }
    check_merged_conflicts(&target_plan, &source_plan, &accepted)?;

    let mut files = Vec::new();
    for index in accepted {
        let raw = raw_files
            .get(index)
            .cloned()
            .ok_or_else(|| format!("$deps in {}: files[{index}] is missing", ctx.source_label))?;
        files.push(raw);
    }

    let mut pip_names: HashSet<String> = target_decl
        .pip
        .iter()
        .map(|spec| pip_package_name(spec))
        .collect();
    let mut pip = Vec::new();
    for spec in &source_decl.pip {
        if pip_names.insert(pip_package_name(spec)) {
            pip.push(spec.clone());
        } else {
            skipped += 1;
        }
    }

    let mut npm_names: HashSet<String> = target_decl
        .npm
        .iter()
        .map(|spec| npm_package_name(spec))
        .collect();
    let mut npm = Vec::new();
    for spec in &source_decl.npm {
        if npm_names.insert(npm_package_name(spec)) {
            npm.push(spec.clone());
        } else {
            skipped += 1;
        }
    }

    Ok(DepsAdditions {
        files,
        pip,
        npm,
        skipped,
    })
}

struct Reuse {
    dest: PathBuf,
    origin: String,
    archive: bool,
    exec: bool,
    owner: Option<String>,
}

impl Reuse {
    fn of(asset: &PlannedAsset, owner: Option<String>) -> Self {
        Self {
            dest: asset.dest.clone(),
            origin: asset.origin.as_str(),
            archive: asset.archive,
            exec: asset.exec,
            owner,
        }
    }

    fn same(&self, asset: &PlannedAsset) -> bool {
        self.origin == asset.origin.as_str()
            && self.archive == asset.archive
            && self.exec == asset.exec
    }
}

/// 合并后所有落点仍不得相等或互相嵌套；解压条目会整片替换，嵌套会互相吞掉。
fn check_merged_conflicts(
    target: &[PlannedAsset],
    source: &[PlannedAsset],
    accepted: &[usize],
) -> Result<(), String> {
    let mut all: Vec<&PlannedAsset> = target.iter().collect();
    for index in accepted {
        if let Some(asset) = source.iter().find(|asset| asset.index == *index) {
            all.push(asset);
        }
    }
    check_conflicts(&all)
}

fn apply_deps(target: &mut Map<String, Value>, additions: &DepsAdditions) {
    if additions.is_empty() {
        return;
    }

    let deps = target
        .entry("$deps".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(object) = deps.as_object_mut() else {
        return;
    };

    push_entries(object, "files", additions.files.iter().cloned());
    push_entries(
        object,
        "pip",
        additions.pip.iter().cloned().map(Value::String),
    );
    push_entries(
        object,
        "npm",
        additions.npm.iter().cloned().map(Value::String),
    );
}

fn push_entries(object: &mut Map<String, Value>, field: &str, items: impl Iterator<Item = Value>) {
    let items: Vec<Value> = items.collect();
    if items.is_empty() {
        return;
    }
    let array = object
        .entry(field.to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Some(array) = array.as_array_mut() {
        array.extend(items);
    }
}

fn report(ctx: &Ctx, outcome: &Outcome) {
    if !outcome.changed {
        eprintln!(
            "Nothing to merge: every alias and dependency already exists in {}",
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
    if outcome.added_deps > 0 {
        eprintln!(
            "Added {} $deps {}",
            outcome.added_deps,
            plural(outcome.added_deps, "entry", "entries")
        );
        eprintln!(
            "Hint: run `byk {} deps install` to install the merged dependencies",
            ctx.key
        );
    }
    if outcome.skipped_deps > 0 {
        eprintln!(
            "Skipped {} duplicate $deps {}",
            outcome.skipped_deps,
            plural(outcome.skipped_deps, "entry", "entries")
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
        let key = "ops".to_string();
        Ctx {
            deps_dir: crate::deps::deps_dir(root, &key),
            key,
            target_path: target,
            source_label: "src".to_string(),
            source_dir: source_dir.map(str::to_string),
            stripped: 0,
        }
    }

    /// `$deps.files[].src` 的落盘形态统一用 `/`，Windows 上也一样。
    fn slash(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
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
    fn deps_are_appended_and_deduplicated_by_name() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, outcome) = merge(
            json!({
                "run": "echo run",
                "$deps": {"pip": ["requests>=2"], "npm": ["chalk@4"]}
            }),
            json!({
                "new": "echo new",
                "$deps": {
                    "pip": ["requests", "click"],
                    "npm": ["chalk@5", "commander"]
                }
            }),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["$deps"]["pip"], json!(["requests>=2", "click"]));
        assert_eq!(target["$deps"]["npm"], json!(["chalk@4", "commander"]));
        assert_eq!(outcome.added_deps, 2);
        assert_eq!(outcome.skipped_deps, 2);
    }

    #[test]
    fn identical_file_entries_are_deduplicated() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let entry = json!({"src": "https://e.com/tool", "name": "tool"});
        let (target, outcome) = merge(
            json!({"$deps": {"files": [entry.clone()]}}),
            json!({"run": "echo run", "$deps": {"files": [entry]}}),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["$deps"]["files"].as_array().unwrap().len(), 1);
        assert_eq!(outcome.added_deps, 0);
        assert_eq!(outcome.skipped_deps, 1);
    }

    #[test]
    fn owned_entries_follow_their_top_level_key() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, outcome) = merge(
            json!({"keep": "echo keep"}),
            json!({
                "deploy": "echo deploy",
                "$deps": {"files": [
                    {"src": "https://e.com/tool", "name": "tool", "owner": "deploy"}
                ]}
            }),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["deploy"], "echo deploy");
        assert_eq!(target["$deps"]["files"][0]["owner"], "deploy");
        assert_eq!(outcome.added_deps, 1);
    }

    #[test]
    fn a_skipped_key_takes_its_owned_entries_with_it() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let (target, outcome) = merge(
            json!({"deploy": "echo old"}),
            json!({
                "deploy": "echo new",
                "$deps": {"files": [
                    {"src": "https://e.com/tool", "name": "tool", "owner": "deploy"}
                ]}
            }),
            &ctx,
        )
        .unwrap();

        assert_eq!(target["deploy"], "echo old");
        assert!(target.get("$deps").is_none());
        assert_eq!(outcome.added_deps, 0);
        assert_eq!(outcome.skipped_deps, 1);
    }

    #[test]
    fn a_broken_owner_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let err = merge(
            json!({}),
            json!({"$deps": {"files": [
                {"src": "https://e.com/tool", "name": "tool", "owner": "missing"}
            ]}}),
            &ctx,
        )
        .unwrap_err();

        assert!(err.contains("not a top-level key"), "{err}");
    }

    #[test]
    fn an_owned_duplicate_cannot_change_owner() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let err = merge(
            json!({"$deps": {"files": [
                {"src": "https://e.com/tool", "name": "tool", "owner": "build"}
            ]}}),
            json!({
                "deploy": "echo deploy",
                "$deps": {"files": [
                    {"src": "https://e.com/tool", "name": "tool", "owner": "deploy"}
                ]}
            }),
            &ctx,
        )
        .unwrap_err();

        assert!(err.contains("drop one of the owners"), "{err}");
    }

    #[test]
    fn different_assets_with_the_same_destination_conflict() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = ctx(temp.path(), None);

        let err = merge(
            json!({"$deps": {"files": [{"src": "https://e.com/a", "name": "tool"}]}}),
            json!({"run": "echo run", "$deps": {"files": [{"src": "https://e.com/b", "name": "tool"}]}}),
            &ctx,
        )
        .unwrap_err();

        assert!(err.contains("lands on"), "{err}");
        assert!(err.contains("different asset"), "{err}");
    }

    #[test]
    fn prepared_sources_are_frozen_before_merging() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        fs::create_dir_all(&project).unwrap();
        let project = crate::utils::path::canonical(&project);
        let source = project.join("src.byk.json");
        fs::write(&source, r#"{"$deps": {"files": ["tool"]}}"#).unwrap();

        let loaded =
            crate::builtin::file::source::load(&source.to_string_lossy(), &layout(temp.path()))
                .unwrap();
        let prepared = prepare(&loaded.data, &loaded.origin, temp.path()).unwrap();
        let source_doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        let (target, _) = merge(
            json!({"run": "echo run"}),
            source_doc,
            &ctx(temp.path(), None),
        )
        .unwrap();

        assert_eq!(
            target["$deps"]["files"],
            json!([format!("{}/tool", slash(&project))])
        );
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
        let prepared = prepare(&loaded.data, &loaded.origin, temp.path()).unwrap();
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"keep": "echo keep"}));
        assert_eq!(prepared.skipped, 1);
    }

    fn layout(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }
}
