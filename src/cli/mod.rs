//! CLI 参数定义与路由提取。
//!
//! 全局选项只认第一个 token；解析结果直接是一次调用的形态（[`Route`]），
//! 调用方不再自己重新解释 `help` / `version` / `trailing` 的组合。

use crate::model::domain::split_method;

/// 一次调用的形态。优先级按解析顺序固定：帮助、版本、内置命令、文件地址、别名。
///
/// 第一个词没有命令这一档：内置命令以 `.` 开头（`byk .check`），其余是别名或
/// 文件地址。别名 key 禁止 `.` 与 `@`，所以 `.` 与 `@` 都是结构上空的命名空间：
/// 首词以 `.` 开头是内置命令，含 `@` 是文件地址，两者不可能是合法别名。
/// 文件地址后接 `.方法`（`alias@ops.set`）是文件对象方法；文件名与域名都不能
/// 含 `.`，所以 `@` 后第一个 `.` 就是方法分隔符。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// `byk` / `byk -h`；`extra` 是选项后多写的词，由调用方拒绝。
    Help { extra: Vec<String> },
    /// `byk -V`；`extra` 同上。
    Version { extra: Vec<String> },
    /// `byk <DOMAIN@NAME> ...`：第一个词是文件地址，其余词只在该文件里查找；
    /// `method` 是 `DOMAIN@NAME.method` 里的方法名（尾点给出空方法）。
    Scope {
        file: String,
        method: Option<String>,
        args: Vec<String>,
    },
    /// `byk .<COMMAND> [ARGS]...`：第一个词以 `.` 开头，`.` 后面是内置命令名；
    /// 空命令（`byk .`）由命令层当 `.help` 处理。
    Command { name: String, args: Vec<String> },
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
            Some(word) if word.starts_with('-') => Route::UnknownOption {
                option: word.to_string(),
            },
            // 首词以 `.` 开头即内置命令；点后的名字与其余词原样交给命令层。
            Some(word) if word.starts_with('.') => Route::Command {
                name: word[1..].to_string(),
                args: args[1..].to_vec(),
            },
            // 首词含 `@` 即文件地址；点后面是文件对象方法。
            // 地址后的 `--` 与 `.command --` 一样只是分隔符。
            Some(word) if word.contains('@') => {
                let (file, method) = split_method(word);
                let rest = &args[1..];
                let args = match rest.first().map(String::as_str) {
                    Some("--") => rest[1..].to_vec(),
                    _ => rest.to_vec(),
                };
                Route::Scope {
                    file: file.to_string(),
                    method: method.map(str::to_string),
                    args,
                }
            }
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
    fn address_in_the_first_token_routes_to_one_file() {
        assert_eq!(
            parse(&["work@hello", "aaa", "bbb"]),
            Route::Scope {
                file: "work@hello".into(),
                method: None,
                args: vec!["aaa".into(), "bbb".into()],
            }
        );
        // 地址后的 `--` 只是分隔符，不进入别名路径
        assert_eq!(
            parse(&["alias@ops", "--", "dev", "build"]),
            Route::Scope {
                file: "alias@ops".into(),
                method: None,
                args: vec!["dev".into(), "build".into()],
            }
        );
        assert_eq!(
            parse(&["work@"]),
            Route::Scope {
                file: "work@".into(),
                method: None,
                args: vec![],
            }
        );
    }

    #[test]
    fn dot_after_the_address_routes_to_a_file_method() {
        assert_eq!(
            parse(&["alias@ops.set", "clean", "--cmd", "go clean -cache"]),
            Route::Scope {
                file: "alias@ops".into(),
                method: Some("set".into()),
                args: vec!["clean".into(), "--cmd".into(), "go clean -cache".into()],
            }
        );
        assert_eq!(
            parse(&["alias@ops.json"]),
            Route::Scope {
                file: "alias@ops".into(),
                method: Some("json".into()),
                args: vec![],
            }
        );
        // 匿名文件也能用方法：`work@.init`
        assert_eq!(
            parse(&["work@.init"]),
            Route::Scope {
                file: "work@".into(),
                method: Some("init".into()),
                args: vec![],
            }
        );
        // 尾点是空方法，由文件层当 `.help` 处理
        assert_eq!(
            parse(&["alias@ops."]),
            Route::Scope {
                file: "alias@ops".into(),
                method: Some(String::new()),
                args: vec![],
            }
        );
        // 地址后的 `--` 在方法形态里同样只是分隔符
        assert_eq!(
            parse(&["alias@ops.set", "--", "clean", "--cmd", "x"]),
            Route::Scope {
                file: "alias@ops".into(),
                method: Some("set".into()),
                args: vec!["clean".into(), "--cmd".into(), "x".into()],
            }
        );
    }

    #[test]
    fn leading_dot_routes_to_a_builtin_command() {
        assert_eq!(
            parse(&[".check", "--json"]),
            Route::Command {
                name: "check".into(),
                args: vec!["--json".into()],
            }
        );
        assert_eq!(
            parse(&[".preview", "work@ops", "build", "--env", "staging"]),
            Route::Command {
                name: "preview".into(),
                args: vec![
                    "work@ops".into(),
                    "build".into(),
                    "--env".into(),
                    "staging".into()
                ],
            }
        );
        // 点后为空：命令层当 `.help`
        assert_eq!(
            parse(&["."]),
            Route::Command {
                name: String::new(),
                args: vec![],
            }
        );
        // 点后的名字按第一个点切开，后面的参数不影响路由
        assert_eq!(
            parse(&[".help", "domain"]),
            Route::Command {
                name: "help".into(),
                args: vec!["domain".into()],
            }
        );
    }

    #[test]
    fn at_sign_after_the_first_token_is_an_argument() {
        assert_eq!(
            parse(&["hello", "work@hello"]),
            Route::Alias {
                words: vec!["hello".into(), "work@hello".into()]
            }
        );
    }

    #[test]
    fn command_option_is_gone() {
        assert_eq!(
            parse(&["--scope", "work@hello"]),
            Route::UnknownOption {
                option: "--scope".into()
            }
        );
        assert_eq!(
            parse(&["-c", "preview", "work@hello"]),
            Route::UnknownOption {
                option: "-c".into()
            }
        );
        assert_eq!(
            parse(&["-c"]),
            Route::UnknownOption {
                option: "-c".into()
            }
        );
    }

    #[test]
    fn builtin_names_are_plain_words_now() {
        // 第一个词不以 `.` 开头就不是命令
        assert_eq!(
            parse(&["file", "alias@ops", "init"]),
            Route::Alias {
                words: vec!["file".into(), "alias@ops".into(), "init".into()]
            }
        );
        assert_eq!(
            parse(&["check", "--json"]),
            Route::Alias {
                words: vec!["check".into(), "--json".into()]
            }
        );
    }

    #[test]
    fn unknown_leading_options_are_not_aliases() {
        // `--paths` / `--check` 撤了：它们并进了内置命令，不再有第二种形态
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
        // `--` 之后按字面别名处理，不识别文件地址与内置命令
        assert_eq!(
            parse(&["--", "work@hello"]),
            Route::Alias {
                words: vec!["work@hello".into()]
            }
        );
        assert_eq!(
            parse(&["--", ".check"]),
            Route::Alias {
                words: vec![".check".into()]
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
    fn unknown_long_options_are_not_aliases() {
        // `--command` 回到普通词，与 `--paths` 一样不再有第二种形态
        assert_eq!(
            parse(&["--command", "paths"]),
            Route::UnknownOption {
                option: "--command".into()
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
}
