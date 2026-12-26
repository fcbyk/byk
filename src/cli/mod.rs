//! CLI 参数定义与路由提取。
//!
//! 全局选项只认第一个 token；解析结果直接是一次调用的形态（[`Route`]），
//! 调用方不再自己重新解释 `help` / `version` / `trailing` 的组合。

/// 一次调用的形态。优先级按解析顺序固定：帮助、版本、`--scope`、`-c`、别名。
///
/// 第一个词没有命令这一档：内置命令只经 `-c` 进入，其余一律是别名。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// `byk` / `byk -h`；`extra` 是选项后多写的词，由调用方拒绝。
    Help { extra: Vec<String> },
    /// `byk -V`；`extra` 同上。
    Version { extra: Vec<String> },
    /// `byk --scope` 没跟文件：打域清单与这个选项的用法。
    ScopeUsage,
    /// `--scope <file>` 换掉查找的根，其余词交给别名。
    Scope { file: String, args: Vec<String> },
    /// `byk -c` 没跟命令名：打内置命令表与这个选项的用法。
    CommandUsage,
    /// `-c <name>`：名字只在内置命令表里找，不回落到别名。
    Command { name: String, args: Vec<String> },
    /// 两个带值的全局选项同时出现：`--scope` 与 `-c` 都指定在哪运行，互斥。
    Conflict,
    /// 未知的前置选项；用 `--` 可把后续词作为别名路径。
    UnknownOption { option: String },
    /// `cli.<object>...`：第一个 token 按点拆成路径，交给对象树下钻；
    /// 其余词原样作为方法参数。与别名查找、引用体系无关。
    Object {
        segments: Vec<String>,
        args: Vec<String>,
    },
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

    pub(crate) fn parse_from(args: &[String]) -> Self {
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
                    Some("--") => Route::Scope {
                        file: value.clone(),
                        args: args[3..].to_vec(),
                    },
                    _ => Route::Scope {
                        file: value.clone(),
                        args: args[2..].to_vec(),
                    },
                },
                _ => Route::ScopeUsage,
            },
            // 和 `--scope` 同一套取值规矩：以 `-` 开头的不是命令名，按没给处理。
            Some("-c") => match args.get(1).map(String::as_str) {
                Some("--scope") => Route::Conflict,
                Some("--") => match args.get(2) {
                    Some(name) if !name.starts_with('-') => Route::Command {
                        name: name.clone(),
                        args: args[3..].to_vec(),
                    },
                    _ => Route::CommandUsage,
                },
                Some(name) if !name.starts_with('-') => Route::Command {
                    name: name.to_string(),
                    args: args[2..].to_vec(),
                },
                _ => Route::CommandUsage,
            },
            Some(word) if word.starts_with('-') => Route::UnknownOption {
                option: word.to_string(),
            },
            // 只认第一个 token：含点就进对象路由，按点拆分（空段保留为一级）。
            Some(word) if word.contains('.') => Route::Object {
                segments: word.split('.').map(str::to_string).collect(),
                args: args[1..].to_vec(),
            },
            Some(_) => Route::Alias {
                words: args.to_vec(),
            },
        };

        Self { route }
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
            parse(&["--scope", "work@hello", "aaa", "bbb"]),
            Route::Scope {
                file: "work@hello".into(),
                args: vec!["aaa".into(), "bbb".into()],
            }
        );
    }

    #[test]
    fn scope_without_value_is_usage() {
        assert_eq!(parse(&["--scope"]), Route::ScopeUsage);
    }

    #[test]
    fn scope_value_that_looks_like_an_option_is_usage() {
        assert_eq!(parse(&["--scope", "--help"]), Route::ScopeUsage);
    }

    #[test]
    fn scope_is_not_recognized_after_the_first_token() {
        assert_eq!(
            parse(&["hello", "--scope", "work@hello"]),
            Route::Alias {
                words: vec!["hello".into(), "--scope".into(), "work@hello".into()]
            }
        );
    }

    #[test]
    fn builtin_names_are_plain_words_now() {
        // 第一个词不再有命令这一档：`file` 只有在 `-c` 之后才是命令
        assert_eq!(
            parse(&["file", "alias@ops", "init"]),
            Route::Alias {
                words: vec!["file".into(), "alias@ops".into(), "init".into()]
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
    fn command_option_without_a_name_is_usage() {
        assert_eq!(parse(&["-c"]), Route::CommandUsage);
        // 值以 `-` 开头按没给处理，与 `--scope --help` 同一套规矩
        assert_eq!(parse(&["-c", "--help"]), Route::CommandUsage);
        assert_eq!(parse(&["-c", "-c"]), Route::CommandUsage);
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
        assert_eq!(
            parse(&["--scope", "work@hello", "-c", "print"]),
            Route::Conflict
        );
        assert_eq!(parse(&["-c", "--scope", "work@hello"]), Route::Conflict);
        // 别名参数里出现 `-c` 不算冲突：选项只在第一个 token 识别
        assert_eq!(
            parse(&["hello", "-c", "print"]),
            Route::Alias {
                words: vec!["hello".into(), "-c".into(), "print".into()]
            }
        );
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

    #[test]
    fn dotted_first_token_enters_the_object_route() {
        assert_eq!(
            parse(&["cli.help"]),
            Route::Object {
                segments: vec!["cli".into(), "help".into()],
                args: vec![],
            }
        );
        assert_eq!(
            parse(&["cli.lang", "zh"]),
            Route::Object {
                segments: vec!["cli".into(), "lang".into()],
                args: vec!["zh".into()],
            }
        );
    }

    #[test]
    fn object_segments_keep_empty_parts() {
        assert_eq!(
            parse(&["cli..x"]),
            Route::Object {
                segments: vec!["cli".into(), "".into(), "x".into()],
                args: vec![],
            }
        );
        assert_eq!(
            parse(&["cli."]),
            Route::Object {
                segments: vec!["cli".into(), "".into()],
                args: vec![],
            }
        );
    }

    #[test]
    fn only_the_first_token_is_split_by_dots() {
        assert_eq!(
            parse(&["cli.lang", "a.b"]),
            Route::Object {
                segments: vec!["cli".into(), "lang".into()],
                args: vec!["a.b".into()],
            }
        );
        // 不带点的第一词仍是普通别名
        assert_eq!(
            parse(&["cli", "x"]),
            Route::Alias {
                words: vec!["cli".into(), "x".into()]
            }
        );
    }

    #[test]
    fn double_dash_still_forces_alias_lookup() {
        assert_eq!(
            parse(&["--", "cli.help"]),
            Route::Alias {
                words: vec!["cli.help".into()]
            }
        );
    }
}
