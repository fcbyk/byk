//! `clone`、`merge` 与 `add` 共用的来源加载：位置参数形态与 `--tap` 索引路由。
//!
//! 三者都只在这里取到已校验的 [`source::Loaded`]，后续写回策略各管各的：
//! clone 落成新文件，merge 并入现有文件，add 先按 [`tap::TapName`] 命名再落盘。

use std::path::Path;

use crate::builtin::file::source;
use crate::builtin::file::verbs::tap;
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

/// `--tap`：完整写法先找本地索引、缺失才回退远程；单 key 只搜本地。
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

/// 单 key：扫描所有本地 tap 索引；坏索引只警告并跳过，绝不回退远程。
fn load_tap_key(key: &str, layout: &PathLayout) -> Result<(source::Loaded, tap::TapName), String> {
    let outcome = tap::search_local(&layout.root_dir, key)?;
    for warning in &outcome.warnings {
        eprintln!("{warning}");
    }

    match outcome.matches.as_slice() {
        [] => Err(tap_key_not_found(key, &outcome, &layout.root_dir)),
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

fn tap_key_not_found(key: &str, outcome: &tap::SearchOutcome, root: &Path) -> String {
    let tap_root = root.join("tap");
    if !outcome.tap_root_exists {
        return format!(
            "No local tap repositories found at {}\nHint: clone a repository to {}/<user>/<repo>",
            tap_root.display(),
            tap_root.display()
        );
    }

    let total = outcome.searched + outcome.skipped;
    if total == 0 {
        return format!(
            "No local tap indexes found under {}\nHint: a tap repository needs byk.tap.json at its root",
            tap_root.display()
        );
    }

    let noun = if total == 1 { "index" } else { "indexes" };
    let mut message = format!(
        "Tap key {:?} was not found in {} local tap {}",
        key, total, noun
    );
    if outcome.skipped > 0 {
        message.push_str(&format!(" ({} skipped)", outcome.skipped));
    }
    message.push_str(
        "\nHint: use the full form --tap <user>/<repo>/<key> to address a specific repository or its remote index",
    );
    message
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
        tap::Target::Local(path) => source::load_file(&path).map_err(|err| match local_index {
            Some(index) => format!(
                "{err}\nHint: the local tap index is authoritative; {} routes {:?} here. Update it or remove it to fall back to the remote index",
                index.display(),
                key
            ),
            None => err,
        }),
        tap::Target::Remote(url) => source::load(&url, layout),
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
