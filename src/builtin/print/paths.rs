//! `paths`：全部目录与别名文件，或其中一个裸路径。
//!
//! 两种形态同属一个请求：不给参数是一份报告（`--json` 可切），给 `<name>` 是
//! 一个裸值，直接进 `$(...)`，此时 `--json` 没有意义。

use crate::i18n::tr;
use crate::model::PathLayout;

use super::layout;
use super::{out, out_json};

/// `paths`：CLI 目录与本次扫描到的别名文件；`paths <name>` 取其中一个裸路径。
pub(super) fn run(args: &[String], json: bool, layout: &PathLayout) -> Result<i32, String> {
    let Some(name) = args.first() else {
        let response = layout::paths(layout);
        return if json {
            out_json(&response)
        } else {
            out(&layout::render_paths(layout, &response))
        };
    };

    // `<name>` 形态：一个裸值，`--json` 在这里没有第二套形态可切
    if json {
        return Err(tr!(
            "--json does not apply to a bare value (use `paths --json` for the JSON report)",
            "--json 不适用于裸值（JSON 报告用 `paths --json`）"
        )
        .to_string());
    }
    if args.len() > 1 {
        return Err(tr!(
            "too many arguments (expected [<name>])",
            "参数过多（应为 [<name>]）"
        )
        .to_string());
    }
    match layout::path_value(name, layout) {
        Some(path) => out(&format!("{}\n", path.display())),
        None => Err(layout::unknown_path_name(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::requests::PATH_NAMES;
    use super::*;

    fn layout() -> PathLayout {
        PathLayout::with_name("fcbyk_test_print_paths")
    }

    #[test]
    fn unknown_path_names_list_the_options() {
        let error = run(&["nope".to_string()], false, &layout()).unwrap_err();
        assert!(error.contains("root, alias, workdir, config"), "{error}");
    }

    #[test]
    fn named_path_rejects_more_than_one_name() {
        let error = run(&["root".to_string(), "alias".to_string()], false, &layout()).unwrap_err();
        assert!(error.contains("too many"), "{error}");
    }

    #[test]
    fn json_is_refused_for_a_bare_value() {
        let error = run(&["root".to_string()], true, &layout()).unwrap_err();
        assert!(error.contains("--json does not apply"), "{error}");
    }

    #[test]
    fn every_path_name_has_a_value() {
        for name in PATH_NAMES {
            assert!(
                run(&[(*name).to_string()], false, &layout()).is_ok(),
                "{name}"
            );
        }
    }
}
