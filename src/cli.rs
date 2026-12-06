//! CLI 参数定义与选项提取。

pub struct Cli {
    pub version: bool,
    pub help: bool,
    pub paths: bool,
    pub check: bool,
    pub scope: ScopeArg,
    pub command: Option<Commands>,
    pub trailing: Vec<String>,
}

/// `--scope` 的三种状态：没写、写了没给文件、给了文件。
pub enum ScopeArg {
    Absent,
    /// 没跟文件：打域清单与这个选项的用法。
    Missing,
    File(String),
}

pub enum Commands {
    Api { request: Vec<String> },
}

impl Cli {
    pub fn parse() -> Self {
        let args: Vec<String> = std::env::args().skip(1).collect();
        Self::parse_from(&args)
    }

    fn parse_from(args: &[String]) -> Self {
        let mut cli = Cli {
            version: false,
            help: false,
            paths: false,
            check: false,
            scope: ScopeArg::Absent,
            command: None,
            trailing: Vec::new(),
        };

        // 全局选项与 `__api__` 只认第一个 token；其余位置（含 `--help`）
        // 一律原样进 trailing，作为别名寻址或参数。
        match args.first().map(String::as_str) {
            Some("__api__") => {
                cli.command = Some(Commands::Api {
                    request: args[1..].to_vec(),
                });
            }
            Some("-v" | "--version") => {
                cli.version = true;
                cli.trailing = args[1..].to_vec();
            }
            Some("-h" | "--help") => {
                cli.help = true;
                cli.trailing = args[1..].to_vec();
            }
            Some("--paths") => {
                cli.paths = true;
                cli.trailing = args[1..].to_vec();
            }
            Some("--check") => {
                cli.check = true;
                cli.trailing = args[1..].to_vec();
            }
            // 唯一带值的全局选项：值以 `-` 开头不是文件名，按没给值处理，
            // 免得 `byk --scope --check` 变成一条查文件的错误。
            Some("--scope") => match args.get(1) {
                Some(value) if !value.starts_with('-') => {
                    cli.scope = ScopeArg::File(value.clone());
                    cli.trailing = args[2..].to_vec();
                }
                _ => cli.scope = ScopeArg::Missing,
            },
            _ => {
                cli.trailing = args.to_vec();
            }
        }

        cli
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Cli::parse_from(&owned)
    }

    fn scope_of(cli: &Cli) -> Option<&str> {
        match &cli.scope {
            ScopeArg::File(value) => Some(value),
            _ => None,
        }
    }

    #[test]
    fn version_flags() {
        for arg in ["-v", "--version"] {
            let cli = parse(&[arg]);
            assert!(cli.version);
            assert!(!cli.help && !cli.paths && !cli.check);
            assert!(cli.command.is_none());
            assert!(cli.trailing.is_empty());
        }
    }

    #[test]
    fn help_flags() {
        for arg in ["-h", "--help"] {
            assert!(parse(&[arg]).help);
        }
    }

    #[test]
    fn only_first_token_is_global_option() {
        let cli = parse(&["--paths", "--check"]);
        assert!(cli.paths && !cli.check);
        assert_eq!(cli.trailing, ["--check"]);
    }

    #[test]
    fn scope_takes_one_value_and_leaves_the_rest() {
        let cli = parse(&["--scope", "work@hello", "aaa", "bbb"]);
        assert_eq!(scope_of(&cli), Some("work@hello"));
        assert_eq!(cli.trailing, ["aaa", "bbb"]);
    }

    #[test]
    fn scope_without_value_is_missing() {
        assert!(matches!(parse(&["--scope"]).scope, ScopeArg::Missing));
    }

    #[test]
    fn scope_value_that_looks_like_an_option_is_missing() {
        let cli = parse(&["--scope", "--check"]);
        assert!(matches!(cli.scope, ScopeArg::Missing));
        assert!(cli.trailing.is_empty());
    }

    #[test]
    fn scope_is_not_recognized_after_the_first_token() {
        let cli = parse(&["hello", "--scope", "work@hello"]);
        assert!(matches!(cli.scope, ScopeArg::Absent));
        assert_eq!(cli.trailing, ["hello", "--scope", "work@hello"]);
    }

    #[test]
    fn api_captures_rest() {
        let cli = parse(&["__api__", "completion", "zsh"]);
        match cli.command {
            Some(Commands::Api { request }) => assert_eq!(request, ["completion", "zsh"]),
            None => panic!("expected __api__ command"),
        }
    }

    #[test]
    fn double_dash_is_not_special() {
        let cli = parse(&["--", "hello", "--help"]);
        assert_eq!(cli.trailing, ["--", "hello", "--help"]);
        assert!(!cli.help);
    }

    #[test]
    fn first_positional_stops_option_parsing() {
        let cli = parse(&["hello", "-v"]);
        assert_eq!(cli.trailing, ["hello", "-v"]);
        assert!(!cli.version);
    }

    #[test]
    fn unknown_option_goes_to_trailing() {
        assert_eq!(parse(&["--xyz"]).trailing, ["--xyz"]);
    }

    #[test]
    fn no_combined_short_flags() {
        let cli = parse(&["-vh"]);
        assert_eq!(cli.trailing, ["-vh"]);
        assert!(!cli.help && !cli.version);
    }
}
