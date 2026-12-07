//! `clone` 的入口参数解析。
//!
//! 来源只占一个位置参数：`@name` / `alias@name`、本地路径、`https://…`，以及
//! `github:` / `gitee:` / `jsdelivr:` / `ghproxy:` 前缀——平台与传输通道都写在
//! 前缀里，所以没有对应的选项。`-t` / `--tap` 走索引路由，`-d` 顺带装依赖。

use crate::builtin::file::verbs::source_load::SourceArg;
use crate::model::PathLayout;
use crate::model::Scope;
use imp::Options;

pub(crate) use imp::prepare;

pub(crate) fn run(
    scope: &Scope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<(), String> {
    imp::apply(scope, stem, parse_args(args)?, layout)
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut source: Option<SourceArg> = None;
    let mut install_deps = false;

    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "-d" || arg == "--deps" {
            install_deps = true;
            continue;
        }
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

    let source = source.ok_or_else(|| "clone requires a source".to_string())?;
    Ok(Options {
        source,
        install_deps,
    })
}

/// 三种来源写法共用同一条「只接受一个」的规则。
fn take_source(slot: &mut Option<SourceArg>, next: SourceArg) -> Result<(), String> {
    if slot.is_some() {
        return Err("clone takes exactly one source".to_string());
    }
    *slot = Some(next);
    Ok(())
}

mod imp {
    //! `clone`：把另一个别名文件复制为当前文件。
    //!
    //! `-d` 在同一次调用里接着装 `$deps`：克隆先落盘再读声明，装依赖失败不回滚。
    //! `$deps.files[].src` 在这里冻结成绝对地址——落盘之后，文件没有自己的位置
    //! 信息，这是相对来源唯一一次能被解释的时刻。

    use std::collections::HashSet;
    use std::path::Path;

    use serde_json::{Map, Value};

    use crate::builtin::file::io::create;
    use crate::builtin::file::io::path::resolve_target;
    use crate::builtin::file::verbs::deps;
    use crate::builtin::file::verbs::source_load::{self, SourceArg};
    use crate::deps::{Origin, freeze_src, parse_deps, pending_var};
    use crate::model::PathLayout;
    use crate::model::Scope;
    use crate::model::build_file_key;
    use crate::resolve::{
        FILE_DIR_VAR, VarTable, expand, is_alias_value, is_meta_object, is_meta_only, parse_clone,
        resolve_table_for,
    };
    use crate::utils::json;
    use crate::utils::path::dir_of;

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        options: Options,
        layout: &PathLayout,
    ) -> Result<(), String> {
        // 先确认目标可用，避免为已存在的文件白跑网络。
        let target = resolve_target(scope, stem, layout)?;
        create::ensure_absent(&target)?;

        let loaded = source_load::load(&options.source, layout)?;
        let path = create::destination(scope, stem, layout)?;
        let prepared = prepare(&loaded.data, &loaded.origin, &layout.root_dir)?;
        create::create(&path, &prepared.body)?;
        // 先报落盘结果：后面的装依赖可能失败，但这行必须已经出现过。
        eprintln!("Cloned {} to {}", loaded.label, path.display());
        if prepared.skipped > 0 {
            eprintln!(
                "Skipped {} {} marked $clone: false",
                prepared.skipped,
                if prepared.skipped == 1 {
                    "alias"
                } else {
                    "aliases"
                }
            );
        }
        if prepared.frozen > 0 {
            eprintln!(
                "Froze {} $deps {}",
                prepared.frozen,
                if prepared.frozen == 1 {
                    "source"
                } else {
                    "sources"
                }
            );
        }

        if options.install_deps {
            install_deps(scope, stem, layout)?;
        }
        Ok(())
    }

    /// 克隆成功后再装依赖。
    ///
    /// 安装不二次确认，进度直接打出来；失败不回滚，提示重跑 `deps install` 比删掉更安全。
    fn install_deps(scope: &Scope, stem: &str, layout: &PathLayout) -> Result<(), String> {
        let hint = format!("byk {} deps install", build_file_key(stem, scope));
        let fail = |err: String| {
            format!("Failed to install dependencies: {err}\nHint: run `{hint}` to retry")
        };

        let (target, declared) = deps::declaration(scope, stem, layout).map_err(fail)?;
        let Some(decl) = declared else {
            eprintln!("Cloned file declares no $deps; nothing to install");
            return Ok(());
        };
        if decl.files.is_empty() && decl.pip.is_empty() && decl.npm.is_empty() {
            eprintln!(
                "Cloned file declares no assets ($deps.files, $deps.pip and $deps.npm are empty)"
            );
            return Ok(());
        }

        deps::install(scope, stem, &target, layout, &decl, false).map_err(fail)
    }

    /// clone 的写回：剔除 `$clone: false` 的子树，并把每条 `$deps.files[].src`
    /// 冻结成绝对地址。
    ///
    /// `changed` 只决定要不要重新序列化；`frozen` 是真正被改写的来源条数。
    #[derive(Debug)]
    pub(crate) struct Prepared {
        pub(crate) body: Vec<u8>,
        pub(crate) frozen: usize,
        pub(crate) skipped: usize,
    }

    pub(crate) fn prepare(
        data: &[u8],
        origin: &Origin,
        byk_root: &Path,
    ) -> Result<Prepared, String> {
        let mut root: Value = serde_json::from_slice(data).map_err(|e| {
            let label = crate::net::mirror::display_url(&origin.as_str());
            format!("Failed to parse source {label}: {e}")
        })?;
        guard_credentials(origin, &root)?;

        let before = top_level_keys(&root);
        let strip = strip_clone_disabled(&mut root)?;
        let pruned = prune_owned_deps(&mut root, &before)?;
        let frozen = freeze_sources(&mut root, origin, byk_root)?;
        let changed = strip.changed || frozen > 0 || pruned > 0;

        let body = if changed {
            encode(&root)?
        } else {
            // 没有标记、没有需要冻结的来源：保持字节副本，连格式都不碰
            data.to_vec()
        };
        Ok(Prepared {
            body,
            frozen,
            skipped: strip.skipped,
        })
    }

    /// 本文件的顶层别名 key；`$` 开头的元数据不算。
    fn top_level_keys(root: &Value) -> HashSet<String> {
        root.as_object()
            .map(|object| {
                object
                    .keys()
                    .filter(|key| !key.starts_with('$'))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 剪掉被 clone 剔除的顶层 key 后，连带删掉 `owner == key` 的依赖条目。
    ///
    /// 只处理本次真的被剪掉的 key：本来就不存在的 owner 保持原样，交给 `--check` 报警。
    fn prune_owned_deps(root: &mut Value, before: &HashSet<String>) -> Result<usize, String> {
        let after = top_level_keys(root);
        let removed: HashSet<&str> = before
            .iter()
            .filter(|key| !after.contains(*key))
            .map(String::as_str)
            .collect();
        if removed.is_empty() {
            return Ok(0);
        }

        let Some(deps) = root.get_mut("$deps").and_then(Value::as_object_mut) else {
            return Ok(0);
        };
        let Some(files) = deps.get_mut("files").and_then(Value::as_array_mut) else {
            return Ok(0);
        };

        let mut pruned = 0;
        files.retain(|item| {
            let keep = item
                .get("owner")
                .and_then(Value::as_str)
                .is_none_or(|owner| !removed.contains(owner));
            if !keep {
                pruned += 1;
            }
            keep
        });
        if pruned == 0 {
            return Ok(0);
        }

        if files.is_empty() {
            deps.remove("files");
        }
        let deps_empty = deps.is_empty();
        if deps_empty && let Some(root) = root.as_object_mut() {
            root.remove("$deps");
        }
        Ok(pruned)
    }

    /// 把 `$deps.files[].src` 展开变量后冻结；相对地址的基准是来源本身。
    ///
    /// 变量表只放来源 `$var`、`${byk_dir}` 与本地来源的 `${file_dir}`。
    /// `${work_dir}` / `${deps_dir}` 与未定义变量都留在结果里，随后报错——它们
    /// 要么是未来调用才确定的目录，要么克隆后会指向别的文件，不能烧进文档。
    fn freeze_sources(root: &mut Value, origin: &Origin, byk_root: &Path) -> Result<usize, String> {
        let Some(deps) = root.get("$deps") else {
            return Ok(0);
        };
        if !deps.is_object() {
            return Err("Source $deps must be an object".to_string());
        }
        let vars = source_vars(root, origin, byk_root);

        let mut frozen = 0;
        if let Some(files) = root
            .get_mut("$deps")
            .and_then(|deps| deps.get_mut("files"))
            .and_then(Value::as_array_mut)
        {
            for (index, item) in files.iter_mut().enumerate() {
                let Some(src) = src_mut(item) else {
                    continue;
                };
                let raw = src.clone();
                let expanded = expand(&raw, &vars);
                if let Some(name) = pending_var(&expanded) {
                    return Err(format!(
                        "files[{index}]: \"src\" still contains \"${{{name}}}\" after expansion\nHint: write the absolute address, or define it in the source's $var"
                    ));
                }
                let next = freeze_src(&expanded, origin)
                    .map_err(|err| format!("files[{index}]: {err}"))?;
                if next != raw {
                    *src = next;
                    frozen += 1;
                }
            }
        }

        // 展开、冻结之后再校验：`base` 与结构错误在这里就失败，
        // 不把一份坏声明落盘。
        parse_deps(root.get("$deps").expect("checked above"))
            .map_err(|err| format!("Source $deps: {err}"))?;
        Ok(frozen)
    }

    fn src_mut(item: &mut Value) -> Option<&mut String> {
        match item {
            Value::String(src) => Some(src),
            Value::Object(object) => match object.get_mut("src") {
                Some(Value::String(src)) => Some(src),
                _ => None,
            },
            _ => None,
        }
    }

    fn source_vars(root: &Value, origin: &Origin, byk_root: &Path) -> VarTable {
        // `src` 只认 `/`，内置目录变量按同一口径展开，别把 Windows 的反斜杠带进来
        let slash = |path: &Path| path.to_string_lossy().replace('\\', "/");
        let mut builtin = VarTable::new();
        builtin.insert("byk_dir".to_string(), slash(byk_root));
        if let Origin::File(path) = origin {
            builtin.insert(FILE_DIR_VAR.to_string(), dir_of(path).replace('\\', "/"));
        }
        resolve_table_for(root, &builtin).0
    }

    /// 凭证不进文档：带凭证的来源不能声明 `$deps`。
    ///
    /// 否则只有两种结局——`src` 带着凭证落盘（会被下一次 clone 带走），
    /// 或者被脱敏后让资产静默 404。两种都不该悄悄发生。
    fn guard_credentials(origin: &Origin, root: &Value) -> Result<(), String> {
        let Origin::Url(url) = origin else {
            return Ok(());
        };
        if !crate::net::mirror::carries_credentials(url) || root.get("$deps").is_none() {
            return Ok(());
        }
        Err(
            "A source URL that carries credentials cannot declare $deps\nHint: keep credentials out of the source URL, or install the assets yourself"
                .to_string(),
        )
    }

    fn encode(root: &Value) -> Result<Vec<u8>, String> {
        Ok(json::pretty_line(root)?.into_bytes())
    }

    /// 按 `$clone` 的继承规则剔除内容；根上没写时默认 `true`。
    ///
    /// 与 `$private` 不同，`false` 的**分组**不整段删除：它只是给子级一个默认值，
    /// 子级写 `true` 仍可重新暴露。真正被删的是别名叶子和剪空后的分组骨架。
    pub(crate) fn strip_clone_disabled(root: &mut Value) -> Result<Strip, String> {
        let Some(object) = root.as_object_mut() else {
            return Ok(Strip::default());
        };
        let root_clone = object.get("$clone").map(parse_clone).unwrap_or(true);
        let mut strip = Strip::default();
        strip_object(object, root_clone, &mut strip);
        if object.remove("$clone").is_some() {
            strip.changed = true;
        }

        // 全部剪空时拒绝落盘：`clone` 不该产出一个空对象
        let empty = is_meta_only(object);
        if empty && (!root_clone || strip.removed) {
            return Err("Nothing to clone: every alias is marked $clone: false".to_string());
        }
        Ok(strip)
    }

    #[derive(Default)]
    pub(crate) struct Strip {
        /// 需要重新序列化：删过内容，或删过 `$clone` 标记
        pub(crate) changed: bool,
        /// 真的删过内容；决定「剪空」是否算失败
        pub(crate) removed: bool,
        /// 被删掉的别名数量，用于 stderr 报告
        pub(crate) skipped: usize,
    }

    fn strip_object(object: &mut Map<String, Value>, inherited: bool, strip: &mut Strip) {
        let keys: Vec<String> = object
            .keys()
            .filter(|key| !key.starts_with('$'))
            .cloned()
            .collect();

        for key in keys {
            let remove = match object.get_mut(&key) {
                None => false,
                Some(Value::Object(inner)) => {
                    // 节点自己的 $clone 优先于父级给的默认值
                    let node_clone = inner.get("$clone").map(parse_clone).unwrap_or(inherited);
                    let is_alias = is_meta_object(inner);
                    if !node_clone && is_alias {
                        strip.removed = true;
                        strip.skipped += 1;
                        true
                    } else {
                        let removed_before = strip.removed;
                        strip_object(inner, node_clone, strip);
                        let children_removed = strip.removed && !removed_before;
                        if inner.remove("$clone").is_some() {
                            strip.changed = true;
                        }
                        // 分组失去全部子节点才剪掉；本来就没写标记的空分组保持原样
                        !is_alias
                            && inner.keys().all(|key| key.starts_with('$'))
                            && (!node_clone || children_removed)
                    }
                }
                Some(value) => {
                    if inherited {
                        false
                    } else {
                        if is_alias_value(value) {
                            strip.skipped += 1;
                        }
                        strip.removed = true;
                        true
                    }
                }
            };

            if remove {
                object.remove(&key);
                strip.changed = true;
                strip.removed = true;
            }
        }
    }

    #[derive(Debug)]
    pub(crate) struct Options {
        pub(crate) source: SourceArg,
        pub(crate) install_deps: bool,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::Origin;
    use imp::{Prepared, prepare};
    use serde_json::Value;
    use serde_json::json;
    use std::fs;

    fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(
            temp.path().to_path_buf(),
            temp.path().join(".byk").join("alias"),
        )
    }

    fn source_file(dir: &std::path::Path, name: &str, content: &str) -> std::path::PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn clones_bytes_exactly() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let content = "{\n  \"z\": \"echo z\",\n\n  \"a\": \"echo a\"\n}";
        let source = source_file(temp.path(), "src.byk.json", content);

        run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(layout.alias_dir().join("ops.byk.json")).unwrap(),
            content
        );
    }

    #[test]
    fn clones_alias_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        source_file(&layout.alias_dir(), "src.byk.json", "{\"a\": \"echo a\"}");

        run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&["alias@src"]),
            &layout,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(layout.alias_dir().join("ops.byk.json")).unwrap(),
            "{\"a\": \"echo a\"}"
        );
    }

    #[test]
    fn refuses_existing_destination() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(temp.path(), "src.byk.json", "{\"a\": \"echo a\"}");
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let path = layout.alias_dir().join("ops.byk.json");
        fs::write(&path, r#"{"keep": "echo keep"}"#).unwrap();

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert_eq!(err, format!("File already exists: {}", path.display()));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"keep": "echo keep"}"#
        );
    }

    #[test]
    fn rejects_missing_source_without_creating_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let missing = temp.path().join("missing.byk.json");

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[missing.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("Source not found:"));
        assert!(!layout.alias_dir().exists());
    }

    #[test]
    fn rejects_link_source() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(temp.path(), "src.byk.json", r#"["other.byk.json"]"#);

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("Source is itself a link:"));
        assert!(!layout.alias_dir().exists());
    }

    #[test]
    fn rejects_invalid_json_source() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(temp.path(), "src.byk.json", "{not json");

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("Failed to parse source"));
    }

    #[test]
    fn rejects_non_object_source() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(temp.path(), "src.byk.json", "42");

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("Source must be a JSON object:"));
    }

    #[test]
    fn keeps_prefixed_sources_verbatim() {
        let raw = |values: &[&str]| match parse_args(&args(values)).unwrap().source {
            SourceArg::Raw(spec) => spec,
            other => panic!("expected a raw source, got {:?}", other),
        };

        assert_eq!(raw(&["github:a/b/c"]), "github:a/b/c");
        assert_eq!(raw(&["gitee:a/b/x"]), "gitee:a/b/x");
        assert_eq!(raw(&["jsdelivr:a/b@v1/x"]), "jsdelivr:a/b@v1/x");
        assert_eq!(raw(&["ghproxy:a/b"]), "ghproxy:a/b");
        assert_eq!(raw(&["-"]), "-");
        assert_eq!(raw(&["a/b/c", "-d"]), "a/b/c");
    }

    #[test]
    fn rejects_the_removed_source_options() {
        // 平台与通道都是前缀，已移除的选项必须报错，而不是被当成路径
        for flag in ["-gh", "--github", "-ge", "--gitee"] {
            assert_eq!(
                parse_args(&args(&[flag, "a/b"])).unwrap_err(),
                format!("Unknown option: {}", flag)
            );
        }
    }

    #[test]
    fn parses_tap_sources() {
        let tap = |values: &[&str]| match parse_args(&args(values)).unwrap().source {
            SourceArg::Tap(spec) => spec,
            other => panic!("expected a tap source, got {:?}", other),
        };

        assert_eq!(tap(&["--tap", "a/b/build"]), "a/b/build");
        assert_eq!(tap(&["-t", "a/b@v1/build"]), "a/b@v1/build");
        assert_eq!(
            parse_args(&args(&["--tap"])).unwrap_err(),
            "Option --tap requires a value"
        );
        assert_eq!(
            parse_args(&args(&["-t"])).unwrap_err(),
            "Option -t requires a value"
        );
        assert_eq!(
            parse_args(&args(&["--tap", "a/b/k", "github:c/d"])).unwrap_err(),
            "clone takes exactly one source"
        );
        assert!(
            parse_args(&args(&["-t", "a/b/k", "-d"]))
                .unwrap()
                .install_deps
        );
    }

    #[test]
    fn parses_install_deps_in_any_position() {
        assert!(parse_args(&args(&["a/b/c", "-d"])).unwrap().install_deps);
        assert!(
            parse_args(&args(&["--deps", "a/b/c"]))
                .unwrap()
                .install_deps
        );
        assert!(!parse_args(&args(&["a/b/c"])).unwrap().install_deps);

        let mixed = parse_args(&args(&["github:a/b/c", "-d"])).unwrap();
        assert!(mixed.install_deps);
        assert!(matches!(mixed.source, SourceArg::Raw(_)));

        assert_eq!(
            parse_args(&args(&["-d"])).unwrap_err(),
            "clone requires a source"
        );
    }

    #[test]
    fn install_deps_skips_without_declaration() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(temp.path(), "src.byk.json", "{\"a\": \"echo a\"}");

        run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap(), "-d"]),
            &layout,
        )
        .unwrap();

        assert!(layout.alias_dir().join("ops.byk.json").is_file());
    }

    #[test]
    fn requires_exactly_one_source() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);

        assert_eq!(
            run(&Scope::Named("alias".into()), "ops", &[], &layout).unwrap_err(),
            "clone requires a source"
        );
        assert_eq!(
            run(
                &Scope::Named("alias".into()),
                "ops",
                &args(&["a", "b"]),
                &layout
            )
            .unwrap_err(),
            "clone takes exactly one source"
        );
    }

    // ---------- prepare：$deps.files src 冻结 ----------

    const DOC: &str = "https://hello.com/sdsd/asfdsg/qwe/we/aa.byk.json";

    fn remote() -> Origin {
        Origin::Url(DOC.to_string())
    }

    fn local(dir: &std::path::Path) -> Origin {
        Origin::File(dir.join("dev.byk.json"))
    }

    fn slash(path: &std::path::Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    fn prepared(content: &str, origin: &Origin, byk_root: &std::path::Path) -> Prepared {
        prepare(content.as_bytes(), origin, byk_root).unwrap()
    }

    fn prepared_doc(content: &str, origin: &Origin, byk_root: &std::path::Path) -> Value {
        serde_json::from_slice(&prepared(content, origin, byk_root).body).unwrap()
    }

    #[test]
    fn prepare_leaves_documents_without_deps_untouched() {
        let content = "{ \"z\": \"echo z\",\n  \"a\": \"echo a\" }";
        let byk = std::path::Path::new("/byk");
        let prepared = prepared(content, &remote(), byk);

        assert_eq!(prepared.frozen, 0);
        assert_eq!(
            prepared.body,
            content.as_bytes(),
            "没有 $deps 就是纯字节副本"
        );
    }

    #[test]
    fn prepare_freezes_remote_relative_sources_into_urls() {
        let byk = std::path::Path::new("/byk");
        let doc = prepared_doc(
            r#"{"$deps": {"files": ["tool", "https://cdn.example.com/a/../b"]}}"#,
            &remote(),
            byk,
        );

        assert_eq!(
            doc["$deps"]["files"],
            json!([
                "https://hello.com/sdsd/asfdsg/qwe/we/tool",
                "https://cdn.example.com/b"
            ])
        );
    }

    #[test]
    fn prepare_rejects_local_sources_from_a_remote_origin() {
        let byk = std::path::Path::new("/byk");
        let temp = tempfile::tempdir().unwrap();
        for bad in [
            format!("\"{}/tool\"", slash(temp.path())),
            r#""~/tool""#.to_string(),
        ] {
            let content = format!(r#"{{"$deps": {{"files": [{bad}]}}}}"#);
            let err = prepare(content.as_bytes(), &remote(), byk).unwrap_err();
            assert!(
                err.contains("local path") || err.contains("must not start with \"~\""),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn prepare_freezes_local_relative_sources_into_paths() {
        let temp = tempfile::tempdir().unwrap();
        let byk = temp.path();
        let doc = prepared_doc(
            r#"{"$deps": {"files": ["./bin/tool", "https://e.com/x"]}}"#,
            &local(temp.path()),
            byk,
        );

        assert_eq!(
            doc["$deps"]["files"],
            json!([
                format!("{}/bin/tool", slash(temp.path())),
                "https://e.com/x"
            ])
        );
    }

    #[test]
    fn prepare_expands_variables_in_sources_only() {
        let temp = tempfile::tempdir().unwrap();
        let byk = temp.path();
        let doc = prepared_doc(
            r#"{
                "$var": {"VER": "v1"},
                "build": "echo ${VER}",
                "$deps": {"files": ["${VER}/tool", "${file_dir}/local"]}
            }"#,
            &local(temp.path()),
            byk,
        );

        // 别名里的变量保留，交给克隆后的文件展开
        assert_eq!(doc["build"], "echo ${VER}");
        assert_eq!(doc["$var"]["VER"], "v1");
        assert_eq!(
            doc["$deps"]["files"],
            json!([
                format!("{}/v1/tool", slash(temp.path())),
                format!("{}/local", slash(temp.path()))
            ])
        );
    }

    #[test]
    fn prepare_rejects_dynamic_variables_in_sources() {
        let byk = std::path::Path::new("/byk");
        let err = prepare(
            br#"{"$deps": {"files": ["${work_dir}/tool"]}}"#,
            &local(std::path::Path::new("/tmp")),
            byk,
        )
        .unwrap_err();

        assert!(err.contains("${work_dir}"), "{err}");
    }

    #[test]
    fn prepare_rejects_the_removed_base_field() {
        let byk = std::path::Path::new("/byk");
        let err = prepare(
            br#"{"$deps": {"base": "/tmp", "files": ["tool"]}}"#,
            &remote(),
            byk,
        )
        .unwrap_err();

        assert!(err.contains("unknown field \"base\""), "{err}");
    }

    #[test]
    fn local_clone_without_deps_stays_byte_exact() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let content = "{\n  \"z\": \"echo z\",\n\n  \"a\": \"echo a\"\n}";
        let source = source_file(temp.path(), "src.byk.json", content);

        run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(layout.alias_dir().join("ops.byk.json")).unwrap(),
            content
        );
    }

    // ---------- prepare：$clone 裁剪 ----------

    fn strip(content: &str) -> Prepared {
        prepared(content, &remote(), std::path::Path::new("/byk"))
    }

    #[test]
    fn prepare_drops_marked_aliases_and_all_tags() {
        let prepared =
            strip(r#"{"keep": "echo keep", "mine": {"$clone": false, "$cmd": "echo mine"}}"#);
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"keep": "echo keep"}));
        assert_eq!(prepared.skipped, 1);
    }

    #[test]
    fn prepare_keeps_the_group_skeleton_for_reexposed_children() {
        let prepared = strip(
            r#"{
                "$clone": false,
                "mine": "echo mine",
                "group": {
                    "$clone": false,
                    "hidden": "echo hidden",
                    "shared": {"$clone": true, "run": "echo run"}
                }
            }"#,
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"group": {"shared": {"run": "echo run"}}}));
        assert_eq!(prepared.skipped, 2);
    }

    #[test]
    fn prepare_drops_owned_deps_with_the_stripped_key() {
        let prepared = strip(
            r#"{
                "keep": "echo keep",
                "mine": {"$clone": false, "$cmd": "echo mine"},
                "$deps": {"files": [
                    {"src": "https://e.com/a", "name": "a", "owner": "mine"},
                    {"src": "https://e.com/b", "name": "b", "owner": "keep"},
                    {"src": "https://e.com/c", "name": "c"}
                ]}
            }"#,
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(
            doc["$deps"]["files"],
            json!([
                {"src": "https://e.com/b", "name": "b", "owner": "keep"},
                {"src": "https://e.com/c", "name": "c"}
            ])
        );
    }

    #[test]
    fn prepare_drops_deps_that_become_empty() {
        let prepared = strip(
            r#"{
                "keep": "echo keep",
                "mine": {"$clone": false, "$cmd": "echo mine"},
                "$deps": {"files": [
                    {"src": "https://e.com/a", "name": "a", "owner": "mine"}
                ]}
            }"#,
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert!(doc.get("$deps").is_none(), "{doc}");
    }

    #[test]
    fn prepare_removes_a_true_tag_without_counting_it_as_skipped() {
        let prepared = strip(r#"{"$clone": true, "build": "echo build"}"#);
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"build": "echo build"}));
        assert_eq!(prepared.skipped, 0);
    }

    #[test]
    fn prepare_refuses_when_every_alias_is_marked() {
        for content in [
            r#"{"$clone": false, "mine": "echo mine"}"#,
            r#"{"mine": {"$clone": false, "$cmd": "echo mine"}}"#,
            r#"{"group": {"$clone": false, "mine": "echo mine"}}"#,
        ] {
            let err =
                prepare(content.as_bytes(), &remote(), std::path::Path::new("/byk")).unwrap_err();
            assert_eq!(
                err, "Nothing to clone: every alias is marked $clone: false",
                "{content}"
            );
        }
    }

    #[test]
    fn prepare_still_clones_an_empty_document() {
        // 没写过 $clone 的空文件维持原行为：clone 出同样的字节副本
        let prepared = prepared("{}", &remote(), std::path::Path::new("/byk"));
        assert_eq!(prepared.body, b"{}");
    }

    #[test]
    fn prepare_keeps_unmarked_empty_groups() {
        // 只有被标记过、或子级被剔除过的空分组才剪掉
        let content = r#"{"group": {}, "keep": "echo keep"}"#;
        let prepared = prepared(content, &remote(), std::path::Path::new("/byk"));
        assert_eq!(prepared.body, content.as_bytes());
    }

    #[test]
    fn prepare_strips_and_freezes_sources_in_one_write() {
        let prepared = strip(
            r#"{
                "$clone": false,
                "mine": "echo mine",
                "keep": {"$cmd": "echo keep", "$clone": true},
                "$deps": {"files": ["tool"]}
            }"#,
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert!(doc.get("mine").is_none());
        assert_eq!(doc["keep"]["$cmd"], "echo keep");
        assert!(doc["keep"].get("$clone").is_none());
        assert_eq!(
            doc["$deps"]["files"],
            json!(["https://hello.com/sdsd/asfdsg/qwe/we/tool"])
        );
        assert_eq!(prepared.skipped, 1);
        assert_eq!(prepared.frozen, 1);
    }

    #[test]
    fn prepare_strips_local_sources_the_same_way() {
        let temp = tempfile::tempdir().unwrap();
        let prepared = prepared(
            r#"{"keep": "echo keep", "mine": {"$clone": false, "$cmd": "echo mine"}}"#,
            &local(temp.path()),
            temp.path(),
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"keep": "echo keep"}));
    }

    #[test]
    fn run_refuses_when_nothing_is_cloneable() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(
            temp.path(),
            "src.byk.json",
            r#"{"$clone": false, "mine": "echo mine"}"#,
        );

        let err = run(
            &Scope::Named("alias".into()),
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert_eq!(err, "Nothing to clone: every alias is marked $clone: false");
        assert!(!layout.alias_dir().join("ops.byk.json").exists());
    }
}
