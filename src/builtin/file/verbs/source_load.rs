//! `clone`、`merge` 共用的来源加载：位置参数形态与 `--tap` 索引路由。
//!
//! 两者都只在这里取到已校验的 [`source::Loaded`]，后续写回策略各管各的：
//! clone 落成新文件，merge 并入现有文件。

use crate::builtin::file::source;
use crate::builtin::file::verbs::tap;
use crate::model::PathLayout;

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
        SourceArg::Tap(spec) => load_tap(spec, layout),
    }
}

/// `--tap`：从仓库根目录取索引，取请求的 key。只认三段式，不读本地索引。
pub(crate) fn load_tap(source: &str, layout: &PathLayout) -> Result<source::Loaded, String> {
    let spec = tap::parse_source(source)?;
    let url = spec.index_url();
    eprintln!("Tap index: {}", url);
    let data = source::fetch_tap_index(&url, layout)?;
    let entry = tap::select(&data, &spec, &url)?;
    let target = tap::remote_target(&spec, &entry)?;
    load_target(&spec.key, target, layout)
}

/// 打印路由结果并加载目标。
fn load_target(
    key: &str,
    target: tap::Target,
    layout: &PathLayout,
) -> Result<source::Loaded, String> {
    match target {
        tap::Target::Remote(url) => {
            // 先报路由结果：目标不存在时也能看出这个键指向了什么。
            eprintln!("Tap {} -> {}", key, crate::net::mirror::display_url(&url));
            source::load(&url, layout)
        }
        tap::Target::Inline {
            label,
            origin,
            data,
        } => {
            eprintln!("Tap {} -> {}", key, label);
            source::validate(&data, &label)?;
            Ok(source::Loaded {
                label,
                data,
                origin,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    #[test]
    fn a_bare_key_is_refused_before_any_request() {
        let temp = tempfile::tempdir().unwrap();

        let err = load_tap("hello", &layout(&temp)).unwrap_err();

        assert!(err.contains("<user>/<repo>"), "{err}");
    }
}
