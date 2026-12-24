//! `byk -c untap`：注销一个 tap。
//!
//! 只删注册表里的名字，不动别名文件本身；必须明确给出一个已注册的 tap 名。

use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::model::taps;

/// 补全说明：本命令的选项与参数位。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "-h" | "--help" => Some(tr!("Show this help", "显示此帮助")),
        "<name>" => Some(tr!("Tap name", "tap 名称")),
        _ => None,
    }
}

/// 补全候选：只补已注册的 tap 名；已经给过名字后不再有候选。
pub(crate) fn complete(args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    if !args.is_empty() {
        return Vec::new();
    }
    taps::load(&layout.config_path())
        .into_keys()
        .filter(|name| name.starts_with(partial))
        .collect()
}

pub(crate) fn run(args: &[String], layout: &PathLayout) -> Result<(), String> {
    match args {
        [name] => unregister(layout, name),
        _ => Err(trf!(
            "untap takes a tap name\nHint: `byk -c untap <tap>`; registered taps are listed by `byk -c tap`",
            "untap 需要一个 tap 名称\n提示：byk -c untap <tap>；已有 tap 用 `byk -c tap` 查看"
        )),
    }
}

fn unregister(layout: &PathLayout, name: &str) -> Result<(), String> {
    let registry = taps::load(&layout.config_path());
    let Some(path) = registry.get(name) else {
        return Err(trf!(
            "No tap named {}\nHint: registered taps are listed by `byk -c tap`",
            "没有名为 {} 的 tap\n提示：已有 tap 用 `byk -c tap` 查看",
            name
        ));
    };

    taps::remove(&layout.config_path(), name)?;
    eprintln!("untapped {} (was {})", name, path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("work"))
    }

    #[test]
    fn untap_removes_the_registration_and_leaves_the_file() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = temp.path().join("hello.byk.json");
        std::fs::write(&file, "{}").unwrap();
        taps::set(&layout.config_path(), "hello", &file).unwrap();

        run(&["hello".to_string()], &layout).unwrap();

        assert!(!taps::load(&layout.config_path()).contains_key("hello"));
        assert!(file.exists(), "注销不该动别名文件本身");
    }

    #[test]
    fn untapping_an_unknown_name_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = run(&["nope".to_string()], &layout).unwrap_err();
        assert!(error.contains("No tap named nope"), "{error}");
    }

    #[test]
    fn bare_untap_reports_a_missing_tap_name() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = run(&[], &layout).unwrap_err();
        assert!(error.contains("untap takes a tap name"), "{error}");
        assert!(error.contains("byk -c tap"), "{error}");
    }

    #[test]
    fn extra_arguments_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let error = run(&["a".to_string(), "b".to_string()], &layout).unwrap_err();
        assert!(error.contains("untap takes a tap name"), "{error}");
    }

    #[test]
    fn complete_offers_registered_taps_only() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);
        let file = temp.path().join("hello.byk.json");
        std::fs::write(&file, "{}").unwrap();
        taps::set(&layout.config_path(), "hello", &file).unwrap();
        taps::set(&layout.config_path(), "ops", &file).unwrap();

        assert_eq!(complete(&[], "", &layout), vec!["hello", "ops"]);
        assert_eq!(complete(&[], "h", &layout), vec!["hello"]);
        assert!(complete(&["hello".to_string()], "", &layout).is_empty());
        assert!(complete(&[], "local", &layout).is_empty());
    }
}
