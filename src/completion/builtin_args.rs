//! 内置命令（`byk file` / `byk config` / `byk shell`）的补全候选：动词、帮助开关与参数。
//!
//! 与 `file_args` 平行：`file` 的语法由 `builtin::file::spec` 定义，内置命令的
//! 语法归各自的模块，所以候选也向它们要，不在这里另写一份名单。

use crate::builtin;
use crate::completion::file_args;
use crate::model::PathLayout;
use crate::model::config::schema;

/// 补全 `file <file> <verb> ...` / `config <verb> ...` / `shell <verb> ...`。
///
/// `prev` 是光标前的完整词，`partial` 是当前词。返回 `None` 表示第一个词不是
/// 已注册的内置命令，调用方继续按别名补全。
pub(crate) fn complete(prev: &[String], partial: &str, layout: &PathLayout) -> Option<Vec<String>> {
    let name = builtin::parse_name(prev.first()?)?;

    // `file` 的第一个词是目标文件，动词在它之后
    if name == "file" {
        return file_args::complete(&prev[1..], partial, layout);
    }

    // 刚敲完命令名：`-` 开头补帮助开关，否则补动词
    if prev.len() == 1 {
        if partial.starts_with('-') {
            return Some(help_flags(partial));
        }
        return Some(verb_candidates(name, partial));
    }

    let verb = prev[1].as_str();
    let args = &prev[2..];

    // 动词之后的 `-h` / `--help` 也是开关，和 `file` 的补全一致
    // `config` 自带 `--new` / `--json`，开关交给它自己的候选表
    if partial.starts_with('-')
        && name != "config"
        && builtin::verbs(name).iter().any(|info| info.name == verb)
    {
        return Some(help_flags(partial));
    }

    match name {
        "config" => Some(config_args(verb, args, partial, layout)),
        "shell" => Some(shell_args(verb, args, partial)),
        _ => Some(Vec::new()),
    }
}

/// `-h` / `--help` 在文件地址后与动词后都是开关；和 `file` 保持一致。
fn help_flags(partial: &str) -> Vec<String> {
    ["--help", "-h"]
        .iter()
        .filter(|flag| flag.starts_with(partial))
        .map(|flag| (*flag).to_string())
        .collect()
}

fn verb_candidates(name: &str, partial: &str) -> Vec<String> {
    builtin::verbs(name)
        .iter()
        .map(|info| info.name)
        .filter(|verb| verb.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// `get` / `set` / `unset` 认设置地址；`set` 的第二位认该地址的候选值。
fn config_args(verb: &str, args: &[String], partial: &str, layout: &PathLayout) -> Vec<String> {
    if partial.starts_with('-') {
        return config_flags(verb, partial);
    }

    let positional: Vec<&String> = args.iter().filter(|arg| !arg.starts_with('-')).collect();

    match (verb, positional.len()) {
        ("get" | "set" | "unset", 0) => schema::candidates(partial, layout.domains()),
        ("set", 1) => schema::value_candidates(positional[0], partial),
        _ => Vec::new(),
    }
}

/// 本文件自己的开关：`--help` 之外，`set` 认 `--new`、`list` 认 `--json`。
fn config_flags(verb: &str, partial: &str) -> Vec<String> {
    let mut flags = vec!["--help", "-h"];
    match verb {
        "set" => flags.push("--new"),
        "list" => flags.push("--json"),
        _ => {}
    }
    flags
        .into_iter()
        .filter(|flag| flag.starts_with(partial))
        .map(str::to_string)
        .collect()
}

/// `add` / `remove` 的第一位是对象，之后没有候选：目标 shell 由运行环境决定，
/// 补一个 `bash` 出来等于教用户去做一件会被拒绝的事。
fn shell_args(verb: &str, args: &[String], partial: &str) -> Vec<String> {
    if partial.starts_with('-') || !matches!(verb, "add" | "remove") || !args.is_empty() {
        return Vec::new();
    }

    builtin::shell::items()
        .into_iter()
        .filter(|candidate| candidate.starts_with(partial))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn fixture() -> (tempfile::TempDir, PathLayout) {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        fs::create_dir_all(layout.alias_dir()).unwrap();
        (temp, layout)
    }

    #[test]
    fn lists_verbs_after_the_command_name() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config"]), "", &layout),
            Some(vec![
                "list".to_string(),
                "get".to_string(),
                "set".to_string(),
                "unset".to_string(),
                "edit".to_string()
            ])
        );
    }

    #[test]
    fn offers_help_flags_after_the_file_and_after_a_verb() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config"]), "-", &layout),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
        assert_eq!(
            complete(&words(&["shell"]), "--", &layout),
            Some(vec!["--help".to_string()])
        );
        // 动词之后也认，和 `file` 一致
        assert_eq!(
            complete(&words(&["shell", "add"]), "-", &layout),
            Some(vec!["--help".to_string(), "-h".to_string()])
        );
        // 未知动词不补，避免把开关补在错误的位置
        assert_eq!(
            complete(&words(&["shell", "bogus"]), "-", &layout),
            Some(Vec::new())
        );
    }

    #[test]
    fn completes_setting_paths() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config", "get"]), "", &layout),
            Some(vec!["net.".to_string(), "domains.".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "unset"]), "net", &layout),
            Some(vec!["net.".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "set"]), "n", &layout),
            Some(vec!["net.".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "set"]), "net.", &layout),
            Some(vec!["net.github".to_string()])
        );
        // 已注册的域直接出现在中间那段
        assert_eq!(
            complete(&words(&["config", "get"]), "domains.", &layout),
            Some(vec!["domains.alias.".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "get"]), "domains.alias.", &layout),
            Some(vec![
                "domains.alias.path".to_string(),
                "domains.alias.merge".to_string()
            ])
        );
    }

    #[test]
    fn completes_setting_values_after_a_path() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config", "set", "net.github"]), "", &layout),
            Some(vec!["direct".to_string(), "ghproxy".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "set", "net.github"]), "g", &layout),
            Some(vec!["ghproxy".to_string()])
        );
        assert_eq!(
            complete(
                &words(&["config", "set", "domains.alias.merge"]),
                "",
                &layout
            ),
            Some(vec!["true".to_string(), "false".to_string()])
        );
        // 路径与整数没有候选
        assert_eq!(
            complete(
                &words(&["config", "set", "domains.alias.path"]),
                "",
                &layout
            ),
            Some(Vec::new())
        );
        // 未知设置项没有候选
        assert_eq!(
            complete(&words(&["config", "set", "net.githb"]), "", &layout),
            Some(Vec::new())
        );
        // 值已给：不再补
        assert_eq!(
            complete(
                &words(&["config", "set", "net.github", "direct"]),
                "",
                &layout
            ),
            Some(Vec::new())
        );
        // `--new` 在路径之前，不影响后面的候选
        assert_eq!(
            complete(&words(&["config", "set", "--new"]), "", &layout),
            Some(vec!["net.".to_string(), "domains.".to_string()])
        );
    }

    #[test]
    fn offers_the_flags_each_verb_owns() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["config", "set"]), "--", &layout),
            Some(vec!["--help".to_string(), "--new".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "list"]), "--", &layout),
            Some(vec!["--help".to_string(), "--json".to_string()])
        );
        assert_eq!(
            complete(&words(&["config", "get"]), "--", &layout),
            Some(vec!["--help".to_string()])
        );
    }

    #[test]
    fn list_takes_no_candidates() {
        let (_temp, layout) = fixture();
        assert_eq!(
            complete(&words(&["config", "list"]), "", &layout),
            Some(Vec::new())
        );
    }

    #[test]
    fn completes_shell_items_and_stops_there() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["shell"]), "", &layout),
            Some(vec!["add".to_string(), "remove".to_string()])
        );
        assert_eq!(
            complete(&words(&["shell", "add"]), "", &layout),
            Some(vec!["completion".to_string()])
        );
        // 对象之后没有候选：目标 shell 由运行环境决定
        assert_eq!(
            complete(&words(&["shell", "add", "completion"]), "", &layout),
            Some(Vec::new())
        );
        assert_eq!(
            complete(&words(&["shell", "add", "completion"]), "b", &layout),
            Some(Vec::new())
        );
        // 对象不对也一样
        assert_eq!(
            complete(&words(&["shell", "add", "path"]), "", &layout),
            Some(Vec::new())
        );
    }

    #[test]
    fn delegates_file_arguments_to_the_file_command() {
        let (_temp, layout) = fixture();

        assert_eq!(
            complete(&words(&["file"]), "", &layout),
            Some(vec!["work@".to_string(), "alias@".to_string()])
        );
        assert_eq!(
            complete(&words(&["file", "alias@ops"]), "i", &layout),
            Some(vec!["init".to_string()])
        );
    }

    #[test]
    fn ignores_tokens_it_does_not_own() {
        let (_temp, layout) = fixture();
        assert_eq!(complete(&words(&["nope"]), "", &layout), None);
        assert_eq!(complete(&words(&["alias@"]), "", &layout), None);
        assert_eq!(complete(&words(&["ops"]), "", &layout), None);
        // `special@config` 不再是域，也不在命令表里
        assert_eq!(complete(&words(&["special@config"]), "", &layout), None);
    }
}
