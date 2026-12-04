//! 内置一级命令的名单：名字与说明。
//!
//! 只有数据，没有分发：`byk -` 的索引、首词补全与报错的「可用命令」都要同一份
//! 名单，各写一遍迟早会不一致。

/// `ALL` 的顺序即帮助页的命令清单与补全的输出顺序。
///
/// 人能直接用的排前面，程序接口与页面入口收尾。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Help,
    Version,
    Paths,
    Check,
    Config,
    Tap,
    Shell,
    File,
    Api,
    Dashboard,
}

impl Command {
    pub(crate) const ALL: &'static [Command] = &[
        Command::Help,
        Command::Version,
        Command::Paths,
        Command::Check,
        Command::Config,
        Command::Tap,
        Command::Shell,
        Command::File,
        Command::Api,
        Command::Dashboard,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Help => "help",
            Self::Version => "version",
            Self::Paths => "paths",
            Self::Check => "check",
            Self::Config => "config",
            Self::Tap => "tap",
            Self::Shell => "shell",
            Self::File => "file",
            Self::Api => "api",
            Self::Dashboard => "dashboard",
        }
    }

    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Help => "List the built-in commands",
            Self::Version => "Print version",
            Self::Paths => "Print CLI paths and file locations",
            Self::Check => "Check alias files for problems",
            Self::Config => "Read and change byk settings",
            Self::Tap => "Manage tap repositories",
            Self::Shell => "Manage the shell startup file",
            Self::File => "Work on an alias file",
            Self::Api => "Read-only interface for programs",
            Self::Dashboard => "Show what you can run here",
        }
    }

    /// 全名查表；`byk -` 的解析与补全都走这里。
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|command| command.name() == raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        let mut names: Vec<&str> = Command::ALL.iter().map(|command| command.name()).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total);
    }

    #[test]
    fn every_name_parses_back() {
        for command in Command::ALL {
            assert_eq!(Command::parse(command.name()), Some(*command));
        }
    }
}
