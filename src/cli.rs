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

        // 一旦第一个位置参数进入 trailing，其后 token 都不再解析为选项。
        let mut positional = false;
        let mut i = 0;
        while i < args.len() {
            let arg = &args[i];

            if positional {
                cli.trailing.push(arg.clone());
                i += 1;
                continue;
            }

            match arg.as_str() {
                "--" => positional = true,
                "__api__" => {
                    cli.command = Some(Commands::Api {
                        request: args[i + 1..].to_vec(),
                    });
                    return cli;
                }
                "-v" | "--version" => cli.version = true,
                "-h" | "--help" => cli.help = true,
                "--paths" => cli.paths = true,
                "--check" => cli.check = true,
                _ => {
                    cli.trailing.push(arg.clone());
                    positional = true;
                }
            }

            i += 1;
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
    fn paths_and_check_flags() {
        let cli = parse(&["--paths", "--check"]);
        assert!(cli.paths && cli.check);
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
    fn double_dash_switches_to_positional() {
        let cli = parse(&["--", "hello", "--help"]);
        assert_eq!(cli.trailing, ["hello", "--help"]);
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
