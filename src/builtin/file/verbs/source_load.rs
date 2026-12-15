//! `clone`、`merge` 共用的来源加载：位置参数形态与 `--tap` 索引路由。
//!
//! 两者都只在这里取到已校验的 [`source::Loaded`]，后续写回策略各管各的：
//! clone 落成新文件，merge 并入现有文件。`--tap` 的脚本条目也在这里变成别名
//! 文件正文，两个动词都照着同一份来源干活。

use std::path::Path;

use crate::builtin::file::script;
use crate::builtin::file::source;
use crate::builtin::file::verbs::tap;
use crate::builtin::tap::{DefaultRepo, default_repo};
use crate::model::PathLayout;
use crate::utils::path::canonical;

/// 来源位置参数的两种写法。
#[derive(Debug)]
pub(crate) enum SourceArg {
    /// 本地路径、`@name` / `alias@name`、URL，或带前缀的仓库简写。
    Raw(String),
    Tap(String),
}

pub(crate) fn load(arg: &SourceArg, layout: &PathLayout) -> Result<source::Loaded, String> {
    match arg {
        SourceArg::Raw(spec) => source::load(spec, layout),
        SourceArg::Tap(spec) => load_tap(spec, layout).map(|(loaded, _)| loaded),
    }
}

/// `--tap`：完整写法先找本地索引、缺失才回退远程；单 key 先问默认仓库，再搜本地。
///
/// 返回值多带一个 [`tap::TapName`]：`add` 要用它拼文件名与账本键，`clone` / `merge`
/// 不看它。身份是路由自己知道的，事后再从标签里反推只会出错。
pub(crate) fn load_tap(
    source: &str,
    layout: &PathLayout,
) -> Result<(source::Loaded, tap::TapName), String> {
    match tap::parse_source(source)? {
        tap::SourceSpec::Full(spec) => {
            let name = spec.name();
            let loaded = load_tap_full(&spec, layout)?;
            Ok((loaded, name))
        }
        tap::SourceSpec::Key(key) => load_tap_key(&key, layout),
    }
}

/// 完整写法：本地索引命中后是权威的，解析错误、缺键、目标缺失都直接失败。
fn load_tap_full(spec: &tap::Spec, layout: &PathLayout) -> Result<source::Loaded, String> {
    let local_path = spec.local_index_path(&layout.root_dir);
    let local_data = match &local_path {
        Some(path) => tap::read_local_index(path)?,
        None => None,
    };

    if let (Some(path), Some(data)) = (local_path, local_data) {
        let index = canonical(&path);
        eprintln!("Tap index: local {}", index.display());
        let label = index.display().to_string();
        let entry =
            tap::select(&data, spec, &label).map_err(|err| local_index_hint(err, &index))?;
        let target = tap::local_target(&index, &spec.key, &entry)
            .map_err(|err| local_index_hint(err, &index))?;
        return load_target(&spec.key, target, layout, Some(&index));
    }

    let url = spec.index_url();
    eprintln!("Tap index: remote {}", url);
    let data = source::fetch_tap_index(&url, layout)?;
    let entry = tap::select(&data, spec, &url)?;
    let target = tap::remote_target(spec, &entry)?;
    load_target(&spec.key, target, layout, None)
}

/// 单 key：配置了默认仓库就先问它，再回头搜其余本地仓库。
///
/// 默认仓库答得上来就到此为止——只有显式的三段写法才能绕过它。答不上来（索引里
/// 没有这个 key、本地没装且 curl 失败）才轮到本地搜索，所以歧义只会发生在默认
/// 仓库以外的两个仓库之间。没配默认仓库时第一步整个不存在，只搜本地索引。
fn load_tap_key(key: &str, layout: &PathLayout) -> Result<(source::Loaded, tap::TapName), String> {
    // 问过默认仓库、它说没有：这份「问了谁、为什么没有」只进最后的报错
    let mut asked: Option<(DefaultRepo, String)> = None;
    if let Some(default) = default_repo(layout) {
        let spec = tap::default_spec(&default, key);
        match load_tap_default(&spec, layout)? {
            DefaultAnswer::Hit(loaded, name) => return Ok((loaded, name)),
            DefaultAnswer::Miss(miss) => asked = Some((default, miss)),
        }
    }

    let skip = asked.as_ref().map(|(default, _)| default.name());
    let outcome = tap::search_local(&layout.root_dir, key, skip.as_deref())?;
    for warning in &outcome.warnings {
        eprintln!("{warning}");
    }

    match outcome.matches.as_slice() {
        [] => Err(tap_key_not_found(
            key,
            asked
                .as_ref()
                .map(|(default, miss)| (default, miss.as_str())),
            &outcome,
            &layout.root_dir,
        )),
        [matched] => {
            eprintln!("Tap index: local {}", matched.index_path.display());
            // 身份先算：目标加载失败时报错里也能看出它属于哪个仓库
            let name = tapped_name(&matched.repo, key)?;
            let target = tap::local_target(&matched.index_path, key, &matched.value)?;
            let loaded = load_target(key, target, layout, None)?;
            Ok((loaded, name))
        }
        many => Err(tap_key_ambiguous(key, many)),
    }
}

/// 默认仓库的回答：给出这个 key，或者说明它为什么没给。
enum DefaultAnswer {
    Hit(source::Loaded, tap::TapName),
    /// 没给出 key 的原因，进「哪儿都没找到」的报错里。
    Miss(String),
}

/// 问默认仓库要一个 key。
///
/// 本地装了它就读本地索引——那份 checkout 与远程是同一个仓库，不必每次等网络；
/// 没装就每次走 curl（不 clone）。远程读不到不是错误：回退由调用方接着搜本地。
fn load_tap_default(spec: &tap::Spec, layout: &PathLayout) -> Result<DefaultAnswer, String> {
    let local_path = spec.local_index_path(&layout.root_dir);
    let local_data = match &local_path {
        Some(path) => tap::read_local_index(path)?,
        None => None,
    };

    if let (Some(path), Some(data)) = (local_path, local_data) {
        let index = canonical(&path);
        eprintln!("Tap index: local {}", index.display());
        let label = index.display().to_string();
        let entry = tap::find_key(&data, &spec.key).map_err(|err| local_index_hint(err, &index))?;
        let Some(entry) = entry else {
            return Ok(DefaultAnswer::Miss(format!("no such key in {label}")));
        };
        let target = tap::local_target(&index, &spec.key, &entry)
            .map_err(|err| local_index_hint(err, &index))?;
        let loaded = load_target(&spec.key, target, layout, Some(&index))?;
        return Ok(DefaultAnswer::Hit(loaded, spec.name()));
    }

    let url = spec.index_url();
    eprintln!("Tap index: remote {}", url);
    let data = match source::fetch_tap_index(&url, layout) {
        Ok(data) => data,
        Err(err) => return Ok(DefaultAnswer::Miss(reason_of(&err).to_string())),
    };

    let entry = match tap::find_key(&data, &spec.key) {
        Ok(entry) => entry,
        Err(err) => return Ok(DefaultAnswer::Miss(format!("{err} in {url}"))),
    };
    let Some(entry) = entry else {
        return Ok(DefaultAnswer::Miss(format!("no such key in {url}")));
    };
    let target = tap::remote_target(spec, &entry)?;
    let loaded = load_target(&spec.key, target, layout, None)?;
    Ok(DefaultAnswer::Hit(loaded, spec.name()))
}

/// 单 key 命中的仓库标识是 `<user>/<repo>`；拼回身份时它必须还是两段。
fn tapped_name(repo: &str, key: &str) -> Result<tap::TapName, String> {
    let Some((user, repo)) = repo.split_once('/') else {
        return Err(format!("Invalid local tap repository key: {:?}", repo));
    };
    Ok(tap::TapName {
        user: user.to_string(),
        repo: repo.to_string(),
        key: key.to_string(),
    })
}

/// 汇总进「哪儿都没找到」时只留第一行：后面的 Hint 属于造成它的那一步，
/// 叠在汇总里会变成两条互相打架的建议。
fn reason_of(message: &str) -> &str {
    message.lines().next().unwrap_or(message)
}

/// 哪儿都没有这个 key：默认仓库的结论在前，本地搜索的结论在后。
fn tap_key_not_found(
    key: &str,
    asked: Option<(&DefaultRepo, &str)>,
    outcome: &tap::SearchOutcome,
    root: &Path,
) -> String {
    let tap_root = root.join("tap");
    let total = outcome.searched + outcome.skipped;
    let mut message = match asked {
        Some((default, miss)) => format!(
            "Tap key {:?} is not in the default repository {}: {miss}",
            key,
            default.name()
        ),
        None => without_default(key, total, outcome.tap_root_exists, &tap_root),
    };

    if asked.is_some() {
        message.push_str(&other_indexes(key, total, outcome, &tap_root));
    }

    let default_hint = match asked.is_some() {
        true => "change the default",
        false => "set a default",
    };
    message.push_str(&format!(
        "\nHint: use the full form --tap <user>/<repo>/<key> to address a specific repository, or {default_hint} with `byk -c config set tap.default <user>/<repo>`"
    ));
    message
}

/// 没配默认仓库时的那一句：它代替「默认仓库没有」的结论，说清本地搜过几个。
fn without_default(key: &str, total: usize, tap_root_exists: bool, tap_root: &Path) -> String {
    match (total, tap_root_exists) {
        (0, false) => format!(
            "Tap key {:?} is not in any local tap index\nNo local tap repositories exist at {}",
            key,
            tap_root.display()
        ),
        (0, true) => format!(
            "Tap key {:?} is not in any local tap index\nNo local tap indexes exist under {}",
            key,
            tap_root.display()
        ),
        (1, _) => format!("Tap key {:?} is not in the only local tap index", key),
        (n, _) => format!(
            "Tap key {:?} is not in any of the {n} local tap indexes",
            key
        ),
    }
}

/// 默认仓库之外还剩几个索引可问；问过默认仓库之后才有这一句。
fn other_indexes(key: &str, total: usize, outcome: &tap::SearchOutcome, tap_root: &Path) -> String {
    let skipped = match outcome.skipped {
        0 => String::new(),
        n => format!(" ({n} skipped)"),
    };
    if !outcome.tap_root_exists {
        return format!(
            "\nNo other local tap repositories exist at {}",
            tap_root.display()
        );
    }
    let noun = if total == 1 { "index" } else { "indexes" };
    match total {
        0 => format!(
            "\nNo other local tap indexes exist under {}",
            tap_root.display()
        ),
        n => format!(
            "\nTap key {:?} is not in the {n} other local tap {noun}{skipped}",
            key
        ),
    }
}

/// 歧义只列裸 spec，不带完整命令：用户可以回到历史命令里改前缀。
fn tap_key_ambiguous(key: &str, matches: &[tap::Match]) -> String {
    let mut message = format!(
        "Tap key {:?} exists in multiple local repositories. Use the full form:",
        key
    );
    for matched in matches {
        message.push_str(&format!("\n  {}/{}", matched.repo, key));
    }
    message
}

/// 打印路由结果并加载目标；目标形态决定走本地还是远程。
///
/// 以脚本后缀结尾的目标不是别名文件，而是按脚本条目生成的别名文件。
fn load_target(
    key: &str,
    target: tap::Target,
    layout: &PathLayout,
    local_index: Option<&Path>,
) -> Result<source::Loaded, String> {
    let label = match &target {
        tap::Target::Local(path) => path.display().to_string(),
        tap::Target::Remote(url) => crate::net::mirror::display_url(url),
        tap::Target::Inline { label, .. } => label.clone(),
    };
    // 先报路由结果：目标不存在时也能看出这个键指向了什么。
    eprintln!("Tap {} -> {}", key, label);

    match target {
        tap::Target::Local(path) => {
            let target = path.to_string_lossy().into_owned();
            let outcome = if script::is_script_target(&target) {
                script::tap_entry(&target, key, layout).map(|data| source::Loaded {
                    label,
                    data,
                    origin: source::Origin::File(path.clone()),
                })
            } else {
                source::load_file(&path)
            };
            outcome.map_err(|err| match local_index {
                Some(index) => format!(
                    "{err}\nHint: the local tap index is authoritative; {} routes {:?} here. Update it or remove it to fall back to the remote index",
                    index.display(),
                    key
                ),
                None => err,
            })
        }
        tap::Target::Remote(url) => {
            if script::is_script_target(&url) {
                let data = script::tap_entry(&url, key, layout)?;
                return Ok(source::Loaded {
                    label,
                    data,
                    origin: source::Origin::Url(url),
                });
            }
            source::load(&url, layout)
        }
        tap::Target::Inline {
            label,
            origin,
            data,
        } => {
            source::validate(&data, &label)?;
            Ok(source::Loaded {
                label,
                data,
                origin,
            })
        }
    }
}

fn local_index_hint(err: String, index: &Path) -> String {
    format!(
        "{err}\nHint: the local tap index is authoritative; update {} or remove it to fall back to the remote index",
        index.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use serde_json::{Value, json};

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    /// 本地 tap 仓库：`tap/aaa/byk-bb/` 下的索引与脚本，不碰网络。
    fn repo(temp: &tempfile::TempDir, index: &str) -> std::path::PathBuf {
        let dir = temp.path().join("tap").join("aaa").join("byk-bb");
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(dir.join("byk.tap.json"), index).unwrap();
        dir
    }

    #[test]
    fn a_script_entry_loads_as_the_alias_file_it_generates() {
        let temp = tempfile::tempdir().unwrap();
        let dir = repo(&temp, r#"{"hello": "scripts/hello.py"}"#);
        let script = dir.join("scripts").join("hello.py");
        fs::write(
            &script,
            "# /// byk-alias\n# pip = [\"rich\"]\n# ///\nprint('hi')\n",
        )
        .unwrap();

        let (loaded, name) = load_tap("aaa/bb/hello", &layout(&temp)).unwrap();

        assert_eq!(
            (name.user.as_str(), name.repo.as_str(), name.key.as_str()),
            ("aaa", "bb", "hello")
        );
        let document: Value = serde_json::from_slice(&loaded.data).unwrap();
        assert_eq!(document["$deps"]["pip"], json!(["rich"]));
        assert_eq!(document["$deps"]["files"][0]["name"], json!("hello.py"));
        assert_eq!(
            document["$deps"]["files"][0]["src"],
            json!(source::Origin::File(canonical(&script)).as_str())
        );
        assert!(
            document["hello"]["$cmd"]
                .as_str()
                .unwrap()
                .starts_with("${python}"),
            "{}",
            document["hello"]["$cmd"]
        );
    }

    #[test]
    fn an_alias_entry_is_still_read_as_json() {
        let temp = tempfile::tempdir().unwrap();
        let dir = repo(&temp, r#"{"hello": "aliases/hello.byk.json"}"#);
        fs::create_dir_all(dir.join("aliases")).unwrap();
        let file = dir.join("aliases").join("hello.byk.json");
        fs::write(&file, r#"{"hello": "echo hi"}"#).unwrap();

        let (loaded, _) = load_tap("aaa/bb/hello", &layout(&temp)).unwrap();

        assert_eq!(loaded.origin, source::Origin::File(canonical(&file)));
        assert_eq!(loaded.data, fs::read(&file).unwrap(), "别名文件原样加载");
    }

    #[test]
    fn a_missing_script_still_names_the_local_index() {
        let temp = tempfile::tempdir().unwrap();
        repo(&temp, r#"{"hello": "scripts/missing.py"}"#);

        let err = load_tap("aaa/bb/hello", &layout(&temp)).unwrap_err();

        assert!(err.starts_with("Script not found:"), "{err}");
        assert!(
            err.contains("the local tap index is authoritative"),
            "{err}"
        );
    }

    /// 没配默认仓库：单 key 直接搜本地索引，不去问任何仓库。
    #[test]
    fn a_single_key_answers_from_the_local_indexes_when_no_default_is_set() {
        let temp = tempfile::tempdir().unwrap();
        repo(&temp, r#"{"hello": "aliases/hello.byk.json"}"#);
        let dir = temp.path().join("tap").join("aaa").join("byk-bb");
        fs::create_dir_all(dir.join("aliases")).unwrap();
        fs::write(
            dir.join("aliases").join("hello.byk.json"),
            r#"{"hello": "echo hi"}"#,
        )
        .unwrap();

        let (_, name) = load_tap("hello", &layout(&temp)).unwrap();

        assert_eq!(
            (name.user.as_str(), name.repo.as_str(), name.key.as_str()),
            ("aaa", "bb", "hello")
        );
    }

    #[test]
    fn a_miss_without_a_default_only_reports_the_local_indexes() {
        let temp = tempfile::tempdir().unwrap();
        repo(&temp, r#"{"other": "aliases/other.byk.json"}"#);

        let err = load_tap("hello", &layout(&temp)).unwrap_err();

        assert!(
            err.starts_with("Tap key \"hello\" is not in the only local tap index"),
            "{err}"
        );
        assert!(!err.contains("default repository"), "{err}");
        assert!(err.contains("set a default with"), "{err}");
    }
}
