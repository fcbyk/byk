//! `clone` 的入口参数解析。
//!
//! 来源只占一个位置参数：`@name` / `alias@name`、本地路径、`https://…`，以及
//! `github:` / `gitee:` 平台前缀——前缀本身就是来源写法，所以没有任何来源选项。

use crate::i18n::{tr, trf};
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
    let mut source: Option<String> = None;
    let mut trust = false;
    for arg in args {
        if arg == "--trust" {
            trust = true;
            continue;
        }
        if arg.starts_with('-') && arg != "-" {
            return Err(trf!("Unknown option: {}", "未知选项：{}", arg));
        }
        if source.is_some() {
            return Err(tr!("clone takes exactly one source", "clone 只接收一个来源").to_string());
        }
        source = Some(arg.clone());
    }
    let source =
        source.ok_or_else(|| tr!("clone requires a source", "clone 需要一个来源").to_string())?;
    Ok(Options { source, trust })
}

mod imp {
    //! `clone`：把另一个别名文件复制为当前文件。

    use crate::i18n::{tr, trf};
    use serde_json::{Map, Value};

    use crate::file::io::create;
    use crate::file::io::path::resolve_target;
    use crate::file::source::{self, Origin};
    use crate::model::PathLayout;
    use crate::model::Scope;
    use crate::resolve::{is_alias_value, is_meta_object, is_meta_only, parse_clone};
    use crate::utils::json;

    pub(crate) fn apply(
        scope: &Scope,
        stem: &str,
        options: Options,
        layout: &PathLayout,
    ) -> Result<(), String> {
        // 先确认目标可用，避免为已存在的文件白跑网络。
        let target = resolve_target(scope, stem, layout)?;
        create::ensure_absent(&target)?;

        let loaded = source::load(&options.source, layout)?;
        apply_loaded(scope, stem, &loaded, options.trust, layout)
    }

    pub(crate) fn apply_loaded(
        scope: &Scope,
        stem: &str,
        loaded: &source::Loaded,
        trust: bool,
        layout: &PathLayout,
    ) -> Result<(), String> {
        let path = create::destination(scope, stem, layout)?;
        let prepared = prepare(&loaded.data, &loaded.origin)?;
        let body = stamp_origin(&prepared.body, &loaded.origin, trust)?;
        create::create(&path, &body)?;
        eprintln!(
            "{}",
            trf!(
                "Cloned {} to {}",
                "已克隆 {} 到 {}",
                loaded.label,
                path.display()
            )
        );
        if prepared.skipped > 0 {
            let noun = if prepared.skipped == 1 {
                tr!("alias", "别名")
            } else {
                tr!("aliases", "别名")
            };
            eprintln!(
                "{}",
                trf!(
                    "Skipped {} {} marked --clone: false",
                    "已跳过 {} 个标记 --clone: false 的{}",
                    prepared.skipped,
                    noun
                )
            );
        }
        Ok(())
    }

    /// clone 的写回：剔除 `--clone: false` 的子树。
    ///
    /// `changed` 只决定要不要重新序列化。
    #[derive(Debug)]
    pub(crate) struct Prepared {
        pub(crate) body: Vec<u8>,
        pub(crate) skipped: usize,
    }

    pub(crate) fn prepare(data: &[u8], origin: &Origin) -> Result<Prepared, String> {
        let mut root: Value = serde_json::from_slice(data).map_err(|e| {
            let label = crate::net::mirror::display_url(&origin.as_str());
            trf!(
                "Failed to parse source {}: {}",
                "解析来源 {} 失败：{}",
                label,
                e
            )
        })?;

        let strip = strip_clone_disabled(&mut root)?;

        let body = if strip.changed {
            encode(&root)?
        } else {
            // 没有标记：保持字节副本，连格式都不碰
            data.to_vec()
        };
        Ok(Prepared {
            body,
            skipped: strip.skipped,
        })
    }

    /// 远程 clone 一律由 byk 重新写入 `--untrust: true`（忽略来源字段），`--trust` 则不写；
    /// 本地 clone 默认原样复制来源标记，`--trust` 会清掉来源的标记。
    pub(crate) fn stamp_origin(
        data: &[u8],
        origin: &Origin,
        trust: bool,
    ) -> Result<Vec<u8>, String> {
        let remote = matches!(origin, Origin::Url(_));
        if !remote && !trust {
            return Ok(data.to_vec());
        }
        let mut root: Value = serde_json::from_slice(data).map_err(|e| {
            let label = crate::net::mirror::display_url(&origin.as_str());
            trf!(
                "Failed to parse source {}: {}",
                "解析来源 {} 失败：{}",
                label,
                e
            )
        })?;
        let Some(object) = root.as_object_mut() else {
            return Ok(data.to_vec());
        };
        let mark_untrusted = remote && !trust;
        let changed = if mark_untrusted {
            if object.get("--untrust") == Some(&Value::Bool(true)) {
                false
            } else {
                object.insert("--untrust".to_string(), Value::Bool(true));
                true
            }
        } else {
            object.remove("--untrust").is_some()
        };
        if changed {
            Ok(json::pretty_line(&root)?.into_bytes())
        } else {
            Ok(data.to_vec())
        }
    }

    fn encode(root: &Value) -> Result<Vec<u8>, String> {
        Ok(json::pretty_line(root)?.into_bytes())
    }

    /// 按 `--clone` 的继承规则剔除内容；根上没写时默认 `true`。
    ///
    /// 与 `--private` 不同，`false` 的**分组**不整段删除：它只是给子级一个默认值，
    /// 子级写 `true` 仍可重新暴露。真正被删的是别名叶子和剪空后的分组骨架。
    pub(crate) fn strip_clone_disabled(root: &mut Value) -> Result<Strip, String> {
        let Some(object) = root.as_object_mut() else {
            return Ok(Strip::default());
        };
        let root_clone = object.get("--clone").map(parse_clone).unwrap_or(true);
        let mut strip = Strip::default();
        strip_object(object, root_clone, &mut strip);
        if object.remove("--clone").is_some() {
            strip.changed = true;
        }

        // 全部剪空时拒绝落盘：`clone` 不该产出一个空对象
        let empty = is_meta_only(object);
        if empty && (!root_clone || strip.removed) {
            return Err(tr!(
                "Nothing to clone: every alias is marked --clone: false",
                "没有可克隆的内容：所有别名都标记了 --clone: false"
            )
            .to_string());
        }
        Ok(strip)
    }

    #[derive(Default)]
    pub(crate) struct Strip {
        /// 需要重新序列化：删过内容，或删过 `--clone` 标记
        pub(crate) changed: bool,
        /// 真的删过内容；决定「剪空」是否算失败
        pub(crate) removed: bool,
        /// 被删掉的别名数量，用于 stderr 报告
        pub(crate) skipped: usize,
    }

    fn strip_object(object: &mut Map<String, Value>, inherited: bool, strip: &mut Strip) {
        let keys: Vec<String> = object
            .keys()
            .filter(|key| !crate::resolve::is_metadata_key(key))
            .cloned()
            .collect();

        for key in keys {
            let remove = match object.get_mut(&key) {
                None => false,
                Some(Value::Object(inner)) => {
                    // 节点自己的 --clone 优先于父级给的默认值
                    let node_clone = inner.get("--clone").map(parse_clone).unwrap_or(inherited);
                    let is_alias = is_meta_object(inner);
                    if !node_clone && is_alias {
                        strip.removed = true;
                        strip.skipped += 1;
                        true
                    } else {
                        let removed_before = strip.removed;
                        strip_object(inner, node_clone, strip);
                        let children_removed = strip.removed && !removed_before;
                        if inner.remove("--clone").is_some() {
                            strip.changed = true;
                        }
                        // 分组失去全部子节点才剪掉；本来就没写标记的空分组保持原样
                        !is_alias && is_meta_only(inner) && (!node_clone || children_removed)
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
        pub(crate) source: String,
        pub(crate) trust: bool,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::source::Origin;
    use imp::{Prepared, prepare};
    use serde_json::Value;
    use serde_json::json;
    use std::fs;

    fn test_layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(
            temp.path().to_path_buf(),
            temp.path().join(".fcbyk").join("alias"),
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
            &Scope::Alias,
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

        run(&Scope::Alias, "ops", &args(&["alias@src"]), &layout).unwrap();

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
            &Scope::Alias,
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
            &Scope::Alias,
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
        let source = source_file(temp.path(), "src.byk.json", r#""other.byk.json""#);

        let err = run(
            &Scope::Alias,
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
            &Scope::Alias,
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
            &Scope::Alias,
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert!(err.starts_with("Source must be a JSON object:"));
    }

    #[test]
    fn keeps_prefixed_sources_verbatim() {
        let raw = |values: &[&str]| parse_args(&args(values)).unwrap().source;

        assert_eq!(raw(&["github:a/b/c"]), "github:a/b/c");
        assert_eq!(raw(&["gitee:a/b/x"]), "gitee:a/b/x");
        assert_eq!(raw(&["jsdelivr:a/b@v1/x"]), "jsdelivr:a/b@v1/x");
        assert_eq!(raw(&["ghproxy:a/b"]), "ghproxy:a/b");
        assert_eq!(raw(&["-"]), "-");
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
    fn requires_exactly_one_source() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);

        assert_eq!(
            parse_args(&args(&["github:a/b", "gitee:c/d/e"])).unwrap_err(),
            "clone takes exactly one source"
        );

        assert_eq!(
            run(&Scope::Alias, "ops", &[], &layout).unwrap_err(),
            "clone requires a source"
        );
        assert_eq!(
            run(&Scope::Alias, "ops", &args(&["a", "b"]), &layout).unwrap_err(),
            "clone takes exactly one source"
        );
    }

    // ---------- prepare ----------

    const DOC: &str = "https://hello.com/sdsd/asfdsg/qwe/we/aa.byk.json";

    fn remote() -> Origin {
        Origin::Url(DOC.to_string())
    }

    fn prepared(content: &str, origin: &Origin) -> Prepared {
        prepare(content.as_bytes(), origin).unwrap()
    }

    #[test]
    fn prepare_leaves_unmarked_documents_untouched() {
        let content = "{ \"z\": \"echo z\",\n  \"a\": \"echo a\" }";
        let prepared = prepared(content, &remote());

        assert_eq!(prepared.body, content.as_bytes(), "没有标记就是纯字节副本");
    }

    // ---------- prepare：--clone 裁剪 ----------

    fn strip(content: &str) -> Prepared {
        prepared(content, &remote())
    }

    #[test]
    fn prepare_drops_marked_aliases_and_all_tags() {
        let prepared =
            strip(r#"{"keep": "echo keep", "mine": {"--clone": false, "--cmd": "echo mine"}}"#);
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"keep": "echo keep"}));
        assert_eq!(prepared.skipped, 1);
    }

    #[test]
    fn prepare_keeps_the_group_skeleton_for_reexposed_children() {
        let prepared = strip(
            r#"{
                "--clone": false,
                "mine": "echo mine",
                "group": {
                    "--clone": false,
                    "hidden": "echo hidden",
                    "shared": {"--clone": true, "run": "echo run"}
                }
            }"#,
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"group": {"shared": {"run": "echo run"}}}));
        assert_eq!(prepared.skipped, 2);
    }

    #[test]
    fn prepare_removes_a_true_tag_without_counting_it_as_skipped() {
        let prepared = strip(r#"{"--clone": true, "build": "echo build"}"#);
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert_eq!(doc, json!({"build": "echo build"}));
        assert_eq!(prepared.skipped, 0);
    }

    #[test]
    fn prepare_refuses_when_every_alias_is_marked() {
        for content in [
            r#"{"--clone": false, "mine": "echo mine"}"#,
            r#"{"mine": {"--clone": false, "--cmd": "echo mine"}}"#,
            r#"{"group": {"--clone": false, "mine": "echo mine"}}"#,
        ] {
            let err = prepare(content.as_bytes(), &remote()).unwrap_err();
            assert_eq!(
                err, "Nothing to clone: every alias is marked --clone: false",
                "{content}"
            );
        }
    }

    #[test]
    fn prepare_still_clones_an_empty_document() {
        // 没写过 --clone 的空文件维持原行为：clone 出同样的字节副本
        let prepared = prepared("{}", &remote());
        assert_eq!(prepared.body, b"{}");
    }

    #[test]
    fn prepare_keeps_unmarked_empty_groups() {
        // 只有被标记过、或子级被剔除过的空分组才剪掉
        let content = r#"{"group": {}, "keep": "echo keep"}"#;
        let prepared = prepared(content, &remote());
        assert_eq!(prepared.body, content.as_bytes());
    }

    #[test]
    fn prepare_strips_and_drops_tags_in_one_write() {
        let prepared = strip(
            r#"{
                "--clone": false,
                "mine": "echo mine",
                "keep": {"--cmd": "echo keep", "--clone": true}
            }"#,
        );
        let doc: Value = serde_json::from_slice(&prepared.body).unwrap();

        assert!(doc.get("mine").is_none());
        assert_eq!(doc["keep"]["--cmd"], "echo keep");
        assert!(doc["keep"].get("--clone").is_none());
        assert_eq!(prepared.skipped, 1);
    }

    #[test]
    fn run_refuses_when_nothing_is_cloneable() {
        let temp = tempfile::tempdir().unwrap();
        let layout = test_layout(&temp);
        let source = source_file(
            temp.path(),
            "src.byk.json",
            r#"{"--clone": false, "mine": "echo mine"}"#,
        );

        let err = run(
            &Scope::Alias,
            "ops",
            &args(&[source.to_str().unwrap()]),
            &layout,
        )
        .unwrap_err();

        assert_eq!(
            err,
            "Nothing to clone: every alias is marked --clone: false"
        );
        assert!(!layout.alias_dir().join("ops.byk.json").exists());
    }

    #[test]
    fn stamp_origin_marks_remote_and_honours_trust() {
        let remote = Origin::Url("https://example.com/a.byk.json".into());
        let local = Origin::File(std::path::PathBuf::from("/tmp/a.byk.json"));

        let marked = imp::stamp_origin(br#"{"run": "echo hi"}"#, &remote, false).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&marked).unwrap(),
            json!({"--untrust": true, "run": "echo hi"})
        );

        // 远程来源自带的 false 会被覆盖成 true
        let forged =
            imp::stamp_origin(br#"{"--untrust": false, "run": "echo hi"}"#, &remote, false)
                .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&forged).unwrap()["--untrust"],
            json!(true)
        );

        let trusted =
            imp::stamp_origin(br#"{"--untrust": true, "run": "echo hi"}"#, &remote, true).unwrap();
        assert!(
            serde_json::from_slice::<Value>(&trusted)
                .unwrap()
                .get("--untrust")
                .is_none()
        );

        // 本地 clone 默认保留来源标记；--trust 清除它
        let copied =
            imp::stamp_origin(br#"{"--untrust": true, "run": "echo hi"}"#, &local, false).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&copied).unwrap()["--untrust"],
            json!(true)
        );
        let cleared =
            imp::stamp_origin(br#"{"--untrust": true, "run": "echo hi"}"#, &local, true).unwrap();
        assert!(
            serde_json::from_slice::<Value>(&cleared)
                .unwrap()
                .get("--untrust")
                .is_none()
        );
    }
}
