//! `byk -c add`：自动命名 + `clone --tap` + `deps install` + 记账。
//!
//! 文件落到默认域，名字是来源三元组拼出来的 `user_repo_key`：带来源让同名 key 能
//! 共存，裸调用名仍由文件内部定义的 key 决定，两件事互不干扰。

use std::fs;
use std::io;

use serde_json::Value;

use crate::builtin::file::io::path::target_path;
use crate::builtin::file::verbs::{clone, deps, source_load};
use crate::model::{DEFAULT_DOMAIN, PathLayout, Scope};
use crate::resolve::validate_filename;

use super::ledger;

pub(super) fn run(source: &str, layout: &PathLayout) -> Result<(), String> {
    let scope = Scope::Named(DEFAULT_DOMAIN.to_string());

    // 身份来自路由本身：单 key 简写要从命中的仓库反推 user/repo，别再从文件名拆。
    let (loaded, name) = source_load::load_tap(source, layout)?;
    let triple = name.triple();
    let stem = ledger::stem_of(&triple);
    if !validate_filename(&stem) {
        // key 允许的字符比文件名宽松：带空格或点号的 key 装进来就再也寻址不到。
        return Err(format!(
            "Not a usable file name: {stem}\nHint: names reject `.`, `@`, `/` and spaces; rename the key in byk.tap.json"
        ));
    }

    check_available(&triple, &stem, layout)?;

    let path = target_path(&layout.alias_dir(), &stem);
    clone::apply_loaded(&scope, &stem, &loaded, layout)?;
    record(&triple, &stem, layout)?;
    eprintln!("Installed {} to {}", triple, path.display());

    install_deps(&scope, &stem, layout)
}

/// 同一个来源只装一次，且不覆盖任何已存在的文件。
fn check_available(triple: &str, stem: &str, layout: &PathLayout) -> Result<(), String> {
    let ledger_path = layout.add_ledger_path();
    let object = ledger::read(&ledger_path)?;

    if object.contains_key(triple) {
        return Err(format!(
            "Already installed: {}\nHint: `byk -c remove {}` first",
            triple, triple
        ));
    }

    // 三元组带 `_` 时两个来源可能拼出同一个 stem；文件能共存的前提是名字不同。
    if let Some((other, _)) = object
        .iter()
        .find(|(_, value)| value.as_str() == Some(stem))
    {
        return Err(format!(
            "File name collision: {:?} and {:?} both map to {}.byk.json\nHint: `byk -c remove {}` first",
            other, triple, stem, other
        ));
    }

    let file = target_path(&layout.alias_dir(), stem);
    match fs::symlink_metadata(&file) {
        Ok(_) => Err(format!(
            "File already exists: {}\nHint: it was not installed by `byk -c add`; move or remove it first",
            file.display()
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Failed to inspect {}: {}", file.display(), e)),
    }
}

/// 先落盘再记账：记账失败时文件已经在，错误里必须说清楚怎么收拾。
fn record(triple: &str, stem: &str, layout: &PathLayout) -> Result<(), String> {
    let path = layout.add_ledger_path();
    let mut object = ledger::read(&path)?;
    object.insert(triple.to_string(), Value::String(stem.to_string()));

    ledger::write(&path, &object).map_err(|err| {
        format!(
            "{err}\nHint: the alias file is on disk but not recorded; delete it or fix {} by hand",
            path.display()
        )
    })
}

/// clone 成功后自动装依赖；文件没有 `$deps` 就是没东西要装。
///
/// 失败不回滚：文件与账本都已落盘，重跑 `deps install` 即可，那比回滚一次落盘安全。
fn install_deps(scope: &Scope, stem: &str, layout: &PathLayout) -> Result<(), String> {
    let (target, declared) = deps::declaration(scope, stem, layout)?;
    match declared {
        Some(decl) => deps::install(scope, stem, &target, layout, &decl, false),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    use crate::builtin::tap;

    type Ledger = serde_json::Map<String, Value>;

    /// 单 key 的查找先问默认仓库；把它装成本地的一份空索引，测试就不碰网络。
    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        let root = temp.path();
        let default = root.join("tap").join("local").join("byk-default");
        fs::create_dir_all(&default).unwrap();
        fs::write(default.join("byk.tap.json"), "{}").unwrap();
        fs::write(
            root.join("byk.config.json"),
            r#"{"tap": {"default": "local/default"}}"#,
        )
        .unwrap();

        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }

    /// 本地 tap 仓库：索引内联一个 `hello`，不经过网络。
    fn tap_with_hello(layout: &PathLayout, user: &str, repo: &str) {
        write_tap(layout, user, repo, r#"{"hello": {"run": "echo hi"}}"#);
    }

    fn write_tap(layout: &PathLayout, user: &str, repo: &str, index: &str) {
        let dir = layout.tap_dir().join(user).join(tap::with_prefix(repo));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("byk.tap.json"), index).unwrap();
    }

    fn ledger_of(layout: &PathLayout) -> Ledger {
        ledger::read(&layout.add_ledger_path()).unwrap()
    }

    fn alias_path(layout: &PathLayout, stem: &str) -> PathBuf {
        layout.alias_dir().join(format!("{stem}.byk.json"))
    }

    #[test]
    fn a_single_key_lands_under_its_source_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        tap_with_hello(&layout, "aaa", "bb");

        run("hello", &layout).unwrap();

        assert_eq!(
            crate::utils::json::read_value(&alias_path(&layout, "aaa_bb_hello")).unwrap(),
            serde_json::json!({"run": "echo hi"})
        );
        assert_eq!(ledger_of(&layout)["aaa/bb/hello"], "aaa_bb_hello");
    }

    #[test]
    fn the_default_repository_answers_before_any_other_local_one() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        write_tap(
            &layout,
            "local",
            "default",
            r#"{"hello": {"run": "echo hi"}}"#,
        );
        write_tap(&layout, "aaa", "bb", r#"{"hello": {"run": "echo other"}}"#);

        run("hello", &layout).unwrap();

        assert_eq!(
            ledger_of(&layout)["local/default/hello"],
            "local_default_hello"
        );
        assert!(
            !alias_path(&layout, "aaa_bb_hello").exists(),
            "默认仓库命中就不该再看别人"
        );
    }

    #[test]
    fn a_full_source_uses_the_same_name_as_the_single_key_form() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        write_tap(&layout, "aaa", "bb", r#"{"hello": {"run": "echo hi"}}"#);

        run("aaa/bb/hello", &layout).unwrap();

        assert!(alias_path(&layout, "aaa_bb_hello").is_file());
        assert_eq!(ledger_of(&layout)["aaa/bb/hello"], "aaa_bb_hello");
    }

    #[test]
    fn installing_twice_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        tap_with_hello(&layout, "aaa", "bb");
        run("hello", &layout).unwrap();

        let err = run("hello", &layout).unwrap_err();

        assert_eq!(
            err,
            "Already installed: aaa/bb/hello\nHint: `byk -c remove aaa/bb/hello` first"
        );
    }

    #[test]
    fn a_hand_made_file_with_the_same_name_is_not_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        tap_with_hello(&layout, "aaa", "bb");
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let path = alias_path(&layout, "aaa_bb_hello");
        fs::write(&path, r#"{"mine": "echo mine"}"#).unwrap();

        let err = run("hello", &layout).unwrap_err();

        assert!(err.starts_with("File already exists:"), "{err}");
        assert!(err.contains("not installed by `byk -c add`"), "{err}");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"mine": "echo mine"}"#
        );
        assert!(ledger_of(&layout).is_empty());
    }

    #[test]
    fn two_sources_that_share_a_stem_do_not_share_a_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        // `a/b/hello` 与账本里先占住 `a_b_hello` 的那个来源撞名
        write_tap(&layout, "a", "b", r#"{"hello": {"run": "echo hi"}}"#);
        fs::create_dir_all(layout.alias_dir()).unwrap();
        let mut object = Ledger::new();
        object.insert(
            "a_b/hello/x".to_string(),
            Value::String("a_b_hello".to_string()),
        );
        crate::utils::json::write_object(&layout.add_ledger_path(), &object).unwrap();

        let err = run("hello", &layout).unwrap_err();

        assert!(err.starts_with("File name collision:"), "{err}");
        assert!(err.contains("`byk -c remove a_b/hello/x`"), "{err}");
    }

    #[test]
    fn a_key_that_cannot_be_a_file_name_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        write_tap(&layout, "aaa", "bb", r#"{"my tool": {"run": "echo hi"}}"#);

        let err = run("my tool", &layout).unwrap_err();

        assert!(err.starts_with("Not a usable file name:"), "{err}");
        assert!(!layout.alias_dir().exists());
        assert!(ledger_of(&layout).is_empty());
    }

    #[test]
    fn a_file_without_deps_installs_without_a_dependency_step() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        tap_with_hello(&layout, "aaa", "bb");

        run("hello", &layout).unwrap();

        assert!(!layout.alias_dir().join(".byk_deps").exists());
    }
}
