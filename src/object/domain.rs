//! `cli.alias.domain`：文件域注册表，读写配置里的 `domains.*`。
//!
//! 只做参数校验、对象面的提示与转发；域名规则、路径校验、落盘仍走配置 schema 与 `Config`。

use serde_json::{Map, Value};

use super::params::{Param, Parsed};
use super::{DOMAIN, help, parse_bool};
use crate::i18n::{tr, trf};
use crate::model::config::schema::{self, Intent};
use crate::model::{Config, DEFAULT_DOMAIN, PathLayout, validate_domain_name};
use crate::outcome::{CommandResult, Outcome};
use crate::utils::io::write_stdout;

pub(super) const LIST_PARAMS: &[Param] = &[Param::with_default("format", "text | json", "text")];
pub(super) const ADD_PARAMS: &[Param] = &[
    Param::required("name", "string"),
    Param::required("path", "string"),
    Param::with_default("merge", "boolean", "false"),
];
pub(super) const REMOVE_PARAMS: &[Param] = &[Param::required("name", "string")];
pub(super) const SET_PARAMS: &[Param] = &[
    Param::required("name", "string"),
    Param::optional("path", "string"),
    Param::optional("merge", "boolean"),
];

pub(super) fn help(_parsed: &Parsed, _layout: &PathLayout) -> CommandResult {
    write_stdout(help::render(&DOMAIN).as_bytes())?;
    Ok(Outcome::Done)
}

/// 列出有效域：文本一行一个域（含默认域，不含内置 `work`），或直接输出域 map 的 JSON。
pub(super) fn list(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let json = parse_format(parsed.value("format"))?;
    let config = Config::load(&layout.config_path());
    print_warning(config.warning());
    for warning in layout.domain_warnings() {
        print_warning(Some(warning));
    }
    for warning in config.value_warnings(layout.domains()) {
        print_warning(Some(&warning));
    }

    let text = if json {
        render_json(layout)?
    } else {
        render_text(layout)
    };
    write_stdout(text.as_bytes())?;
    Ok(Outcome::Done)
}

fn render_text(layout: &PathLayout) -> String {
    let mut output = String::new();
    for domain in layout.domains().iter() {
        output.push_str(&format!(
            "{}  {}  merge={}",
            domain.name,
            domain.root.display(),
            domain.merge
        ));
        if domain.name == DEFAULT_DOMAIN {
            output.push_str(&format!("  {}", tr!("(default)", "（默认）")));
        }
        output.push('\n');
    }
    output
}

fn render_json(layout: &PathLayout) -> Result<String, String> {
    let mut domains = Map::new();
    for domain in layout.domains().iter() {
        domains.insert(
            domain.name.clone(),
            serde_json::json!({
                "path": domain.root.to_string_lossy(),
                "merge": domain.merge,
            }),
        );
    }
    crate::utils::json::pretty_line(&Value::Object(domains))
}

/// 登记一个新域：`path` 必须已存在，`merge` 只认对象模式布尔。
pub(super) fn add(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let name = parsed.value("name");
    let path = parsed.value("path");
    let merge = parse_merge("domain.add", parsed.value("merge"))?;
    check_name(name)?;
    if is_registered(name, layout) {
        return Err(already_registered(name));
    }

    let domains = layout.domains();
    let path_target = resolve_field(name, "path", layout, Intent::Write { create: true })?;
    let merge_target = if merge {
        Some(resolve_field(
            name,
            "merge",
            layout,
            Intent::Write { create: true },
        )?)
    } else {
        None
    };

    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let saved_path = config.set(&path_target, path, domains)?;
    let saved_merge = match merge_target {
        Some(target) => Some(config.set(&target, "true", domains)?),
        None => None,
    };
    super::setting::save(&config, &layout.config_path())?;

    eprintln!("domains.{name}.path = {saved_path}");
    if let Some(value) = saved_merge {
        eprintln!("domains.{name}.merge = {value}");
    }
    Ok(Outcome::Done)
}

/// 修改已登记的域；至少给出 `path` 或 `merge` 之一。
pub(super) fn set(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let name = parsed.value("name");
    let path = parsed.get("path");
    let merge = match parsed.get("merge") {
        Some(raw) => Some(parse_merge("domain.set", raw)?),
        None => None,
    };
    if path.is_none() && merge.is_none() {
        return Err(trf!(
            "domain.set needs path or merge",
            "domain.set 需要 path 或 merge"
        ));
    }
    check_name(name)?;
    if !is_registered(name, layout) {
        return Err(unknown_domain_add(name));
    }

    let domains = layout.domains();
    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let mut confirmations: Vec<(String, String)> = Vec::new();
    if let Some(path) = path {
        let target = resolve_field(name, "path", layout, Intent::Write { create: false })?;
        let value = config.set(&target, path, domains)?;
        confirmations.push((format!("domains.{name}.path"), value));
    }
    if let Some(merge) = merge {
        let target = resolve_field(name, "merge", layout, Intent::Write { create: false })?;
        let raw = if merge { "true" } else { "false" };
        let value = config.set(&target, raw, domains)?;
        confirmations.push((format!("domains.{name}.merge"), value));
    }
    super::setting::save(&config, &layout.config_path())?;

    for (key, value) in confirmations {
        eprintln!("{key} = {value}");
    }
    Ok(Outcome::Done)
}

/// 注销一个域；默认域 `alias` 删除覆盖、回到默认根。
pub(super) fn remove(parsed: &Parsed, layout: &PathLayout) -> CommandResult {
    let name = parsed.value("name");
    check_name(name)?;
    if !is_registered(name, layout) {
        return Err(unknown_domain_list(name));
    }

    let domains = layout.domains();
    let target = schema::resolve(&format!("domains.{name}"), domains, Intent::Read)?;
    let mut config = Config::load(&layout.config_path());
    print_warning(config.warning());
    let note = config.unset(&target)?;
    super::setting::save(&config, &layout.config_path())?;
    eprintln!("{note}");
    Ok(Outcome::Done)
}

fn parse_format(format: &str) -> Result<bool, String> {
    match format {
        "text" => Ok(false),
        "json" => Ok(true),
        other => Err(trf!(
            "domain.list takes text or json for format, got {:?}",
            "domain.list 的 format 只接受 text 或 json，得到 {:?}",
            other
        )),
    }
}

fn parse_merge(path: &str, raw: &str) -> Result<bool, String> {
    parse_bool(raw).ok_or_else(|| {
        trf!(
            "{} takes true, false, or a number for merge, got {:?}",
            "{} 的 merge 只接受 true、false 或数字，得到 {:?}",
            path,
            raw
        )
    })
}

fn check_name(name: &str) -> Result<(), String> {
    if !validate_domain_name(name) {
        return Err(trf!(
            "Invalid domain name: {:?}\nHint: a lowercase letter first, then letters, digits, `-` or `_`",
            "域名无效：{:?}\n提示：首字符为小写字母，后面可接字母、数字、`-` 或 `_`",
            name
        ));
    }
    if name == "work" {
        return Err(trf!(
            "Domain name {:?} is reserved\nHint: `work@` is built in",
            "域名 {:?} 是保留名\n提示：`work@` 是内置的",
            name
        ));
    }
    Ok(())
}

fn is_registered(name: &str, layout: &PathLayout) -> bool {
    layout.domains().get(name).is_some() || name == DEFAULT_DOMAIN
}

fn resolve_field(
    name: &str,
    field: &str,
    layout: &PathLayout,
    intent: Intent,
) -> Result<schema::Target, String> {
    schema::resolve(&format!("domains.{name}.{field}"), layout.domains(), intent)
}

fn already_registered(name: &str) -> String {
    trf!(
        "Domain {:?} is already registered\nHint: use domain.set to change it",
        "域 {:?} 已经登记\n提示：用 domain.set 修改它",
        name
    )
}

fn unknown_domain_add(name: &str) -> String {
    trf!(
        "Unknown domain: {:?}\nHint: use domain.add to register it",
        "未知域：{:?}\n提示：用 domain.add 登记它",
        name
    )
}

fn unknown_domain_list(name: &str) -> String {
    trf!(
        "Unknown domain: {:?}\nHint: use domain.list to see what is registered",
        "未知域：{:?}\n提示：用 domain.list 查看已登记的域",
        name
    )
}

fn print_warning(warning: Option<&str>) {
    if let Some(warning) = warning {
        eprintln!("{warning}");
    }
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

    fn reload(temp: &tempfile::TempDir) -> PathLayout {
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    fn call(
        path: &str,
        params: &'static [Param],
        values: &[&str],
        layout: &PathLayout,
    ) -> CommandResult {
        let parsed = crate::object::params::parse(path, params, &args(values))?;
        let name = path.rsplit('.').next().unwrap();
        match name {
            "add" => add(&parsed, layout),
            "set" => set(&parsed, layout),
            "remove" => remove(&parsed, layout),
            _ => unreachable!(),
        }
    }

    fn strip_ansi(text: &str) -> String {
        let mut output = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                output.push(c);
            }
        }
        output
    }

    #[test]
    fn list_text_shows_the_default_domain_and_not_work() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = render_text(&layout);
        assert_eq!(
            text,
            format!(
                "alias  {}  merge=true  (default)\n",
                temp.path().join("alias").display()
            )
        );
        assert!(!text.contains("work"), "{text}");
    }

    #[test]
    fn list_json_is_a_direct_map_of_domains() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        let text = render_json(&layout).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value["alias"]["path"],
            serde_json::json!(temp.path().join("alias").to_string_lossy())
        );
        assert_eq!(value["alias"]["merge"], serde_json::json!(true));
        assert!(value.get("domains").is_none(), "{text}");
    }

    #[test]
    fn list_rejects_unknown_formats() {
        let error = parse_format("yaml").err().unwrap();
        assert_eq!(
            error,
            "domain.list takes text or json for format, got \"yaml\""
        );
    }

    #[test]
    fn add_registers_a_domain_with_a_path_and_optional_merge() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        fs::create_dir_all(&proj).unwrap();
        let raw = proj.to_string_lossy().into_owned();
        let layout = layout(&temp);

        call("cli.alias.domain.add", ADD_PARAMS, &["proj", &raw], &layout).unwrap();

        let value: Value =
            serde_json::from_str(&fs::read_to_string(layout.config_path()).unwrap()).unwrap();
        assert_eq!(value["domains"]["proj"]["path"], serde_json::json!(raw));
        assert!(value["domains"]["proj"].get("merge").is_none());

        let reloaded = reload(&temp);
        assert!(reloaded.domains().get("proj").is_some());

        // merge=true 一并登记
        let other = temp.path().join("other");
        fs::create_dir_all(&other).unwrap();
        call(
            "cli.alias.domain.add",
            ADD_PARAMS,
            &["other", &other.to_string_lossy(), "merge=true"],
            &layout,
        )
        .unwrap();
        let reloaded = reload(&temp);
        assert!(reloaded.domains().get("other").unwrap().merge);
    }

    #[test]
    fn add_rejects_registered_reserved_invalid_and_missing_paths() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        fs::create_dir_all(&proj).unwrap();
        let raw = proj.to_string_lossy().into_owned();
        let layout = layout(&temp);

        assert_eq!(
            call(
                "cli.alias.domain.add",
                ADD_PARAMS,
                &["alias", &raw],
                &layout
            )
            .err(),
            Some(
                "Domain \"alias\" is already registered\nHint: use domain.set to change it"
                    .to_string()
            )
        );
        assert_eq!(
            call("cli.alias.domain.add", ADD_PARAMS, &["work", &raw], &layout).err(),
            Some("Domain name \"work\" is reserved\nHint: `work@` is built in".to_string())
        );
        assert_eq!(
            call("cli.alias.domain.add", ADD_PARAMS, &["Bad", &raw], &layout).err(),
            Some(
                "Invalid domain name: \"Bad\"\nHint: a lowercase letter first, then letters, digits, `-` or `_`"
                    .to_string()
            )
        );
        let missing = temp.path().join("missing");
        let error = call(
            "cli.alias.domain.add",
            ADD_PARAMS,
            &["proj", &missing.to_string_lossy()],
            &layout,
        )
        .err()
        .unwrap();
        assert!(error.contains("Not a directory"), "{error}");
    }

    #[test]
    fn add_rejects_non_boolean_merge() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        fs::create_dir_all(&proj).unwrap();
        let layout = layout(&temp);

        assert_eq!(
            call(
                "cli.alias.domain.add",
                ADD_PARAMS,
                &["proj", &proj.to_string_lossy(), "yes"],
                &layout
            )
            .err(),
            Some("domain.add takes true, false, or a number for merge, got \"yes\"".to_string())
        );
        // 数字按布尔转换
        call(
            "cli.alias.domain.add",
            ADD_PARAMS,
            &["proj", &proj.to_string_lossy(), "1"],
            &layout,
        )
        .unwrap();
        assert!(reload(&temp).domains().get("proj").unwrap().merge);
    }

    #[test]
    fn set_changes_path_and_merge_and_requires_at_least_one() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        let moved = temp.path().join("moved");
        fs::create_dir_all(&proj).unwrap();
        fs::create_dir_all(&moved).unwrap();
        let layout = layout(&temp);
        call(
            "cli.alias.domain.add",
            ADD_PARAMS,
            &["proj", &proj.to_string_lossy()],
            &layout,
        )
        .unwrap();
        // 每次调用都是新进程：重新构造布局，域注册表才包含刚登记的域。
        let layout = reload(&temp);

        assert_eq!(
            call("cli.alias.domain.set", SET_PARAMS, &["proj"], &layout).err(),
            Some("domain.set needs path or merge".to_string())
        );

        call(
            "cli.alias.domain.set",
            SET_PARAMS,
            &["proj", "merge=true"],
            &layout,
        )
        .unwrap();
        assert!(reload(&temp).domains().get("proj").unwrap().merge);

        let moved_raw = moved.to_string_lossy().into_owned();
        call(
            "cli.alias.domain.set",
            SET_PARAMS,
            &["proj", &format!("path={moved_raw}"), "merge=false"],
            &layout,
        )
        .unwrap();
        let reloaded = reload(&temp);
        let domain = reloaded.domains().get("proj").unwrap();
        assert_eq!(domain.root, moved);
        assert!(!domain.merge);
    }

    #[test]
    fn set_rejects_unknown_domains_and_alias_merge_false() {
        let temp = tempfile::tempdir().unwrap();
        let layout = layout(&temp);

        assert_eq!(
            call(
                "cli.alias.domain.set",
                SET_PARAMS,
                &["proj", "merge=true"],
                &layout
            )
            .err(),
            Some("Unknown domain: \"proj\"\nHint: use domain.add to register it".to_string())
        );

        let error = call(
            "cli.alias.domain.set",
            SET_PARAMS,
            &["alias", "merge=false"],
            &layout,
        )
        .err()
        .unwrap();
        assert!(error.contains("always joins bare lookups"), "{error}");
    }

    #[test]
    fn remove_unregisters_domains_and_resets_alias() {
        let temp = tempfile::tempdir().unwrap();
        let proj = temp.path().join("proj");
        fs::create_dir_all(&proj).unwrap();
        let layout = layout(&temp);
        call(
            "cli.alias.domain.add",
            ADD_PARAMS,
            &["proj", &proj.to_string_lossy()],
            &layout,
        )
        .unwrap();
        let layout = reload(&temp);

        call("cli.alias.domain.remove", REMOVE_PARAMS, &["proj"], &layout).unwrap();
        assert!(reload(&temp).domains().get("proj").is_none());

        assert_eq!(
            call("cli.alias.domain.remove", REMOVE_PARAMS, &["nope"], &layout).err(),
            Some(
                "Unknown domain: \"nope\"\nHint: use domain.list to see what is registered"
                    .to_string()
            )
        );
        assert_eq!(
            call("cli.alias.domain.remove", REMOVE_PARAMS, &["work"], &layout).err(),
            Some("Domain name \"work\" is reserved\nHint: `work@` is built in".to_string())
        );
        // alias 永远算已登记；未覆盖时提示未配置
        call(
            "cli.alias.domain.remove",
            REMOVE_PARAMS,
            &["alias"],
            &layout,
        )
        .unwrap();
    }

    #[test]
    fn domain_help_lists_the_five_functions() {
        let text = strip_ansi(&help::render(&DOMAIN));

        assert!(text.contains("domain.help()"), "{text}");
        assert!(
            text.contains("domain.list(format: text | json = text)"),
            "{text}"
        );
        assert!(
            text.contains("domain.add(name: string, path: string, merge: boolean = false)"),
            "{text}"
        );
        assert!(text.contains("domain.remove(name: string)"), "{text}");
        assert!(
            text.contains("domain.set(name: string, path?: string, merge?: boolean)"),
            "{text}"
        );
        assert!(text.contains("# merge: join bare lookups"), "{text}");
        assert!(
            text.contains("# At least one of path or merge is required"),
            "{text}"
        );
    }

    #[test]
    fn domain_help_rejects_arguments() {
        let error = crate::object::params::parse("cli.alias.domain.help", &[], &args(&["extra"]))
            .err()
            .unwrap();
        assert_eq!(
            error,
            "cli.alias.domain.help takes no arguments, got \"extra\""
        );
    }
}
