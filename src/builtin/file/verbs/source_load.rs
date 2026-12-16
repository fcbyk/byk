//! `clone`、`merge` 共用的来源加载：`tap:` 前缀路由与普通来源。
//!
//! 两者都只在这里取到已校验的 [`source::Loaded`]，后续写回策略各管各的：
//! clone 落成新文件，merge 并入现有文件。

use crate::builtin::file::source;
use crate::builtin::file::verbs::tap;
use crate::i18n::trf;
use crate::model::PathLayout;

/// `tap:` 是唯一由 byk 解析的来源前缀；其余写法交给 [`source::load`]。
pub(crate) fn load(spec: &str, layout: &PathLayout) -> Result<source::Loaded, String> {
    match spec.strip_prefix("tap:") {
        Some(index) => load_tap(index, layout),
        None => source::load(spec, layout),
    }
}

/// `tap:user/repo[@ref]/key`：从仓库根目录取索引，取请求的 key。只认三段式，不读本地索引。
fn load_tap(source: &str, layout: &PathLayout) -> Result<source::Loaded, String> {
    let spec = tap::parse_source(source)?;
    let url = spec.index_url();
    eprintln!("{}", trf!("Tap index: {}", "Tap 索引：{}", url));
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
            eprintln!(
                "{}",
                trf!(
                    "Tap {} -> {}",
                    "Tap {} -> {}",
                    key,
                    crate::net::mirror::display_url(&url)
                )
            );
            source::load(&url, layout)
        }
        tap::Target::Inline {
            label,
            origin,
            data,
        } => {
            eprintln!("{}", trf!("Tap {} -> {}", "Tap {} -> {}", key, label));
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

        let err = load("tap:hello", &layout(&temp)).unwrap_err();

        assert!(err.contains("<user>/<repo>"), "{err}");
    }
}
