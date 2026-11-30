//! CLI 参数定义与选项提取。

pub struct Cli {
    pub version: bool,
    pub help: bool,
    pub paths: bool,
    pub check: bool,
    pub command: Option<Commands>,
    pub trailing: Vec<String>,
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
            _ => {
                cli.trailing = args.to_vec();
            }
        }

        cli
    }
}

/// 供帮助页输出：硬编码全局选项，顺序与字段定义一致。
pub fn extract_options() -> Vec<(String, String)> {
    vec![
        ("--version, -v".to_string(), "Print version".to_string()),
        ("--help, -h".to_string(), "Print help".to_string()),
        (
            "--paths".to_string(),
            "Print CLI paths and file locations".to_string(),
        ),
        (
            "--check".to_string(),
            "Check alias files for problems".to_string(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Cli::parse_from(&owned)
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

    #[test]
    fn extract_options_matches_fields() {
        assert_eq!(
            extract_options(),
            vec![
                ("--version, -v".to_string(), "Print version".to_string()),
                ("--help, -h".to_string(), "Print help".to_string()),
                (
                    "--paths".to_string(),
                    "Print CLI paths and file locations".to_string(),
                ),
                (
                    "--check".to_string(),
                    "Check alias files for problems".to_string(),
                ),
            ]
        );
    }
}
