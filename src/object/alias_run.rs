//! `cli.alias.run`：在一个别名文件里运行别名。
//!
//! `scope` 是 `DOMAIN@NAME` 形式的文件 key，后面的词是别名路径与参数（原样交给 scoped 查找）；
//! 运行前做别名目录级完整性检查，锁坏时拦截所有别名执行。

use super::params::{Param, Parsed};
use crate::i18n::trf;
use crate::model::PathLayout;
use crate::outcome::CommandResult;

pub(super) const PARAMS: &[Param] = &[
    Param::required("scope", "string"),
    Param::rest("args", "string[]"),
];

pub(super) fn run(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    // 与顶层别名路由同一道执行门禁：锁只按目录判断，坏了就拦截所有别名执行。
    let check = crate::integrity::check_dir(&layout.alias_dir());
    if let Some(message) = crate::integrity::report::route_block(&check) {
        return Err(message);
    }
    let scope = parsed.value("scope");
    let Some((scope_kind, stem)) = crate::resolve::parse_scope(scope) else {
        return Err(trf!(
            "Invalid scope: {} (expected DOMAIN@NAME, e.g. work@hello)",
            "无效作用域：{}（应为 DOMAIN@NAME，例如 work@hello）",
            scope
        ));
    };
    let Some(address) = crate::resolve::FileAddress::new(layout, &scope_kind, &stem) else {
        return Err(trf!(
            "Alias file not found: {}@{}",
            "找不到别名文件：{}@{}",
            scope_kind.name(),
            stem
        ));
    };
    crate::alias::run_file(&address, parsed.rest(), layout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn layout(temp: &tempfile::TempDir) -> PathLayout {
        fs::create_dir_all(temp.path().join("cli")).unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn parse(values: &[&str]) -> Result<Parsed, String> {
        crate::object::params::parse("cli.alias.run", PARAMS, &args(values))
    }

    #[test]
    fn scope_is_required_and_rest_is_positional_only() {
        assert_eq!(
            parse(&[]).err(),
            Some("cli.alias.run is missing required parameters: scope".to_string())
        );

        let parsed = parse(&["work@ops", "build", "--env", "prod"]).unwrap();
        assert_eq!(parsed.value("scope"), "work@ops");
        assert_eq!(parsed.rest(), &args(&["build", "--env", "prod"]));
    }

    #[test]
    fn invalid_scope_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let error = run(&parse(&["nope"]).unwrap(), &layout(&temp))
            .err()
            .unwrap();
        assert_eq!(
            error,
            "Invalid scope: nope (expected DOMAIN@NAME, e.g. work@hello)"
        );
    }

    #[test]
    fn missing_file_reports_the_file_error() {
        let temp = tempfile::tempdir().unwrap();
        let error = run(&parse(&["alias@nope", "build"]).unwrap(), &layout(&temp))
            .err()
            .unwrap();
        assert_eq!(error, "Alias file not found: alias@nope");
    }
}
