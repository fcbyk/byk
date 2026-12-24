//! CLI 参数定义与路由提取。
//!
//! 全局选项只认第一个 token；解析结果直接是一次调用的形态（[`Route`]），
//! 调用方不再自己重新解释 `help` / `version` / `trailing` 的组合。

/// 一次调用的形态。优先级按解析顺序固定：帮助、版本、`--scope`、`--only-resolve`、`--list` / `-l`、`-c`、别名。
///
/// 第一个词没有命令这一档：内置命令只经 `-c` 进入，其余一律是别名。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// `byk` / `byk -h`；`extra` 是选项后多写的词，由调用方拒绝。
    Help { extra: Vec<String> },
    /// `byk -V`；`extra` 同上。
    Version { extra: Vec<String> },
    /// `byk --scope` 没跟值：`--scope` 必须带 `<TAP | PATH>`，报缺少参数。
    MissingScope,
    /// `--scope <TAP | PATH>` 换掉查找的根，其余词交给别名。
    Scope { file: String, args: Vec<String> },
    /// `--only-resolve [--scope <file>] [--] <key> [args...]`：只解析别名并输出 JSON。
    OnlyResolve {
        scope: Option<String>,
        words: Vec<String>,
    },
    /// `--only-resolve --scope` 没跟文件。
    OnlyResolveMissingScopeFile,
    /// `--list [COUNT]` / `-l [COUNT]`：列出合并空间里的别名。
    List { words: Vec<String> },
    /// `--list` / `-l` 与 `-c` 互斥：前者只列别名，后者只跑内置命令。
    ListConflict,
    /// `--list` / `-l` 与 `--scope` 互斥：清单永远来自合并空间。
    ListScopeConflict,
    /// `byk -c` 没跟命令名：`-c` 必须带一个命令名，报缺少参数。
    MissingCommand,
    /// `-c <name>`：名字只在内置命令表里找，不回落到别名。
    Command { name: String, args: Vec<String> },
    /// 两个带值的全局选项同时出现：`--scope` 与 `-c` 都指定在哪运行，互斥。
    Conflict,
    /// `--only-resolve` 与 `-c` 互斥：前者只解析别名，后者只跑内置命令。
    OnlyResolveConflict,
    /// 未知的前置选项；用 `--` 可把后续词作为别名路径。
    UnknownOption { option: String },
    /// 默认路由：合并空间按空格寻址。
    Alias { words: Vec<String> },
}

pub(crate) struct Cli {
    pub(crate) route: Route,
}

impl Cli {
    pub fn parse() -> Self {
        let args: Vec<String> = std::env::args().skip(1).collect();
        Self::parse_from(&args)
    }

    fn parse_from(args: &[String]) -> Self {
        let route = match args.first().map(String::as_str) {
            None => Route::Help { extra: Vec::new() },
            Some("--") => Route::Alias {
                words: args[1..].to_vec(),
            },
            Some("-V" | "--version") => Route::Version {
                extra: args[1..].to_vec(),
            },
            Some("-h" | "--help") => Route::Help {
                extra: args[1..].to_vec(),
            },
            // 带值的全局选项：值以 `-` 开头不是文件名，按没给值处理，
            // 免得 `byk --scope --help` 变成一条查文件的错误。
            Some("--scope") => match args.get(1) {
                Some(value) if !value.starts_with('-') => match args.get(2).map(String::as_str) {
                    Some("-c") => Route::Conflict,
                    Some("--only-resolve") => {
                        parse_only_resolve_tail(Some(value.clone()), &args[3..])
                    }
                    Some("--list" | "-l") => Route::ListScopeConflict,
                    Some("--") => Route::Scope {
                        file: value.clone(),
                        args: args[3..].to_vec(),
                    },
                    _ => Route::Scope {
                        file: value.clone(),
                        args: args[2..].to_vec(),
                    },
                },
                _ => Route::MissingScope,
            },
            Some("--only-resolve") => parse_only_resolve(&args[1..]),
            Some("--list" | "-l") => parse_list(&args[1..]),
            // 和 `--scope` 同一套取值规矩：以 `-` 开头的不是命令名，按没给处理。
            Some("-c") => match args.get(1).map(String::as_str) {
                Some("--scope") => Route::Conflict,
                Some("--only-resolve") => Route::OnlyResolveConflict,
                Some("--list" | "-l") => Route::ListConflict,
                Some("--") => match args.get(2) {
                    Some(name) if !name.starts_with('-') => Route::Command {
                        name: name.clone(),
                        args: args[3..].to_vec(),
                    },
                    _ => Route::MissingCommand,
                },
                Some(name) if !name.starts_with('-') => Route::Command {
                    name: name.to_string(),
                    args: args[2..].to_vec(),
                },
                _ => Route::MissingCommand,
            },
            Some(word) if word.starts_with('-') => Route::UnknownOption {
                option: word.to_string(),
            },
            Some(_) => Route::Alias {
                words: args.to_vec(),
            },
        };

        Self { route }
    }
}

/// `--only-resolve` 之后：可选一个 `--scope <file>`，然后 `--` 或直接是别名路径。
fn parse_only_resolve(rest: &[String]) -> Route {
    if rest.first().map(String::as_str) == Some("--scope") {
        return match rest.get(1) {
            Some(value) if !value.starts_with('-') => {
                parse_only_resolve_tail(Some(value.clone()), &rest[2..])
            }
            _ => Route::OnlyResolveMissingScopeFile,
        };
    }
    parse_only_resolve_tail(None, rest)
}

/// `--only-resolve` 的尾部：`--` 结束选项解析，其余以 `-` 开头的词报未知选项。
fn parse_only_resolve_tail(scope: Option<String>, tail: &[String]) -> Route {
    match tail.first().map(String::as_str) {
        Some("--") => Route::OnlyResolve {
            scope,
            words: tail[1..].to_vec(),
        },
        Some("-c") => Route::OnlyResolveConflict,
        Some(word) if word.starts_with('-') => Route::UnknownOption {
            option: word.to_string(),
        },
        _ => Route::OnlyResolve {
            scope,
            words: tail.to_vec(),
        },
    }
}

/// `--list` / `-l` 之后：可选一个计数；`--` 结束选项解析，其余以 `-` 开头的词报未知选项。
fn parse_list(rest: &[String]) -> Route {
    match rest.first().map(String::as_str) {
        Some("--") => Route::List {
            words: rest[1..].to_vec(),
        },
        Some("--scope") => Route::ListScopeConflict,
        Some("-c") => Route::ListConflict,
        // `--json` 留给清单自己报「没有 JSON 形态」，与旧的内置命令一致
        Some("--json") => Route::List {
            words: rest.to_vec(),
        },
        Some(word) if word.starts_with('-') => Route::UnknownOption {
            option: word.to_string(),
        },
        _ => Route::List {
            words: rest.to_vec(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Route {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Cli::parse_from(&owned).route
    }

    #[test]
    fn version_flags() {
        for arg in ["-V", "--version"] {
            assert_eq!(parse(&[arg]), Route::Version { extra: vec![] });
        }
    }

    #[test]
    fn help_flags_and_bare_byk_share_the_page() {
        for args in [&[][..], &["-h"][..], &["--help"][..]] {
            assert_eq!(parse(args), Route::Help { extra: vec![] });
        }
    }

    #[test]
    fn extra_words_after_early_exit_options_stay_for_the_caller() {
        assert_eq!(
            parse(&["-h", "aaa"]),
            Route::Help {
                extra: vec!["aaa".into()]
            }
        );
        assert_eq!(
            parse(&["--version", "bbb"]),
            Route::Version {
                extra: vec!["bbb".into()]
            }
        );
    }

    #[test]
    fn scope_takes_one_value_and_leaves_the_rest() {
        assert_eq!(
            parse(&["--scope", "hello", "aaa", "bbb"]),
            Route::Scope {
                file: "hello".into(),
                args: vec!["aaa".into(), "bbb".into()],
            }
        );
    }

    #[test]
    fn scope_without_value_is_missing_value() {
        assert_eq!(parse(&["--scope"]), Route::MissingScope);
    }

    #[test]
    fn scope_value_that_looks_like_an_option_is_missing_value() {
        assert_eq!(parse(&["--scope", "--help"]), Route::MissingScope);
    }

    #[test]
    fn scope_is_not_recognized_after_the_first_token() {
        assert_eq!(
            parse(&["hello", "--scope", "hello"]),
            Route::Alias {
                words: vec!["hello".into(), "--scope".into(), "hello".into()]
            }
        );
    }

    #[test]
    fn builtin_names_are_plain_words_now() {
        // 第一个词不再有命令这一档：内置命令只从 `-c` 之后进入
        assert_eq!(
            parse(&["config", "set", "lang"]),
            Route::Alias {
                words: vec!["config".into(), "set".into(), "lang".into()]
            }
        );
        assert_eq!(
            parse(&["add", "hello"]),
            Route::Alias {
                words: vec!["add".into(), "hello".into()]
            }
        );
    }

    #[test]
    fn unknown_leading_options_are_not_aliases() {
        // `--paths` / `--check` 撤了：它们并进了 `-c` 的内置命令，不再有第二种形态
        assert_eq!(
            parse(&["--paths"]),
            Route::UnknownOption {
                option: "--paths".into()
            }
        );
    }

    #[test]
    fn double_dash_ends_global_option_parsing() {
        assert_eq!(
            parse(&["--", "hello", "--help"]),
            Route::Alias {
                words: vec!["hello".into(), "--help".into()]
            }
        );
    }

    #[test]
    fn first_positional_stops_option_parsing() {
        assert_eq!(
            parse(&["hello", "-V"]),
            Route::Alias {
                words: vec!["hello".into(), "-V".into()]
            }
        );
    }

    #[test]
    fn unknown_option_is_reported_as_an_option() {
        assert_eq!(
            parse(&["--xyz"]),
            Route::UnknownOption {
                option: "--xyz".into()
            }
        );
    }

    #[test]
    fn command_option_names_a_builtin_explicitly() {
        assert_eq!(
            parse(&["-c", "print", "resolve", "dev"]),
            Route::Command {
                name: "print".into(),
                args: vec!["resolve".into(), "dev".into()],
            }
        );
    }

    #[test]
    fn unknown_long_options_are_not_aliases() {
        // 只剩 `-c`：`--command` 回到普通词，与 `--paths` 一样不再有第二种形态
        assert_eq!(
            parse(&["--command", "paths"]),
            Route::UnknownOption {
                option: "--command".into()
            }
        );
    }

    #[test]
    fn command_option_without_a_name_is_missing_value() {
        assert_eq!(parse(&["-c"]), Route::MissingCommand);
        // 值以 `-` 开头按没给处理，与 `--scope --help` 同一套规矩
        assert_eq!(parse(&["-c", "--help"]), Route::MissingCommand);
        assert_eq!(parse(&["-c", "-c"]), Route::MissingCommand);
    }

    #[test]
    fn command_option_leaves_unknown_names_to_the_command_route() {
        // 认不认这个名字是内置命令表的事，解析层不判断
        assert_eq!(
            parse(&["-c", "nope"]),
            Route::Command {
                name: "nope".into(),
                args: vec![],
            }
        );
    }

    #[test]
    fn command_and_scope_are_mutually_exclusive() {
        assert_eq!(parse(&["--scope", "hello", "-c", "print"]), Route::Conflict);
        assert_eq!(parse(&["-c", "--scope", "hello"]), Route::Conflict);
        // 别名参数里出现 `-c` 不算冲突：选项只在第一个 token 识别
        assert_eq!(
            parse(&["hello", "-c", "print"]),
            Route::Alias {
                words: vec!["hello".into(), "-c".into(), "print".into()]
            }
        );
    }

    #[test]
    fn only_resolve_takes_the_alias_and_its_arguments() {
        assert_eq!(
            parse(&["--only-resolve", "dev", "build", "--env", "prod"]),
            Route::OnlyResolve {
                scope: None,
                words: vec!["dev".into(), "build".into(), "--env".into(), "prod".into()],
            }
        );
    }

    #[test]
    fn only_resolve_pairs_with_scope_in_either_order() {
        let expected = Route::OnlyResolve {
            scope: Some("ops".into()),
            words: vec!["build".into()],
        };
        assert_eq!(
            parse(&["--only-resolve", "--scope", "ops", "build"]),
            expected
        );
        assert_eq!(
            parse(&["--scope", "ops", "--only-resolve", "build"]),
            expected
        );
    }

    #[test]
    fn only_resolve_supports_double_dash_for_dash_prefixed_keys() {
        assert_eq!(
            parse(&["--only-resolve", "--", "-deploy"]),
            Route::OnlyResolve {
                scope: None,
                words: vec!["-deploy".into()],
            }
        );
        assert_eq!(
            parse(&["--only-resolve", "--scope", "ops", "--", "-deploy"]),
            Route::OnlyResolve {
                scope: Some("ops".into()),
                words: vec!["-deploy".into()],
            }
        );
        assert_eq!(
            parse(&["--scope", "ops", "--only-resolve", "--", "-deploy"]),
            Route::OnlyResolve {
                scope: Some("ops".into()),
                words: vec!["-deploy".into()],
            }
        );
    }

    #[test]
    fn only_resolve_rejects_other_leading_options() {
        assert_eq!(
            parse(&["--only-resolve", "--bogus", "build"]),
            Route::UnknownOption {
                option: "--bogus".into()
            }
        );
        assert_eq!(
            parse(&["--scope", "ops", "--only-resolve", "--bogus"]),
            Route::UnknownOption {
                option: "--bogus".into()
            }
        );
    }

    #[test]
    fn only_resolve_without_a_key_is_left_to_the_caller() {
        assert_eq!(
            parse(&["--only-resolve"]),
            Route::OnlyResolve {
                scope: None,
                words: vec![],
            }
        );
        assert_eq!(
            parse(&["--only-resolve", "--scope"]),
            Route::OnlyResolveMissingScopeFile
        );
        assert_eq!(
            parse(&["--only-resolve", "--scope", "--help"]),
            Route::OnlyResolveMissingScopeFile
        );
    }

    #[test]
    fn only_resolve_and_command_option_are_mutually_exclusive() {
        assert_eq!(
            parse(&["--only-resolve", "-c", "paths"]),
            Route::OnlyResolveConflict
        );
        assert_eq!(
            parse(&["-c", "--only-resolve", "paths"]),
            Route::OnlyResolveConflict
        );
        // 别名参数里的 `-c` 仍归别名
        assert_eq!(
            parse(&["--only-resolve", "build", "-c", "paths"]),
            Route::OnlyResolve {
                scope: None,
                words: vec!["build".into(), "-c".into(), "paths".into()],
            }
        );
    }

    #[test]
    fn list_takes_an_optional_count() {
        assert_eq!(parse(&["--list"]), Route::List { words: vec![] });
        assert_eq!(
            parse(&["--list", "2"]),
            Route::List {
                words: vec!["2".into()],
            }
        );
        assert_eq!(
            parse(&["--list", "--", "2"]),
            Route::List {
                words: vec!["2".into()],
            }
        );
    }

    #[test]
    fn short_list_is_the_same_option() {
        assert_eq!(parse(&["-l"]), Route::List { words: vec![] });
        assert_eq!(
            parse(&["-l", "2"]),
            Route::List {
                words: vec!["2".into()],
            }
        );
        assert_eq!(
            parse(&["-l", "--", "2"]),
            Route::List {
                words: vec!["2".into()],
            }
        );
    }

    #[test]
    fn list_keeps_json_for_its_own_message() {
        for flag in ["--list", "-l"] {
            assert_eq!(
                parse(&[flag, "--json"]),
                Route::List {
                    words: vec!["--json".into()],
                }
            );
        }
    }

    #[test]
    fn list_rejects_other_leading_options() {
        for flag in ["--list", "-l"] {
            assert_eq!(
                parse(&[flag, "--bogus"]),
                Route::UnknownOption {
                    option: "--bogus".into()
                }
            );
            assert_eq!(
                parse(&[flag, "-1"]),
                Route::UnknownOption {
                    option: "-1".into()
                }
            );
        }
    }

    #[test]
    fn list_and_command_option_are_mutually_exclusive() {
        for flag in ["--list", "-l"] {
            assert_eq!(parse(&[flag, "-c", "check"]), Route::ListConflict);
            assert_eq!(parse(&["-c", flag, "check"]), Route::ListConflict);
        }
        // 别名参数里的 `-c` 仍归别名
        assert_eq!(
            parse(&["hello", "-c", "check"]),
            Route::Alias {
                words: vec!["hello".into(), "-c".into(), "check".into()]
            }
        );
    }

    #[test]
    fn list_and_scope_are_mutually_exclusive() {
        for flag in ["--list", "-l"] {
            assert_eq!(parse(&[flag, "--scope", "ops"]), Route::ListScopeConflict);
            assert_eq!(parse(&["--scope", "ops", flag]), Route::ListScopeConflict);
        }
    }

    #[test]
    fn no_combined_short_flags() {
        assert_eq!(
            parse(&["-Vh"]),
            Route::UnknownOption {
                option: "-Vh".into()
            }
        );
    }
}
