//! `ref.<name>` / `alias.anon` 背后的别名文件对象。
//!
//! 对象本身可调用（执行文件里的别名），子命令与 `file` 的动词一一对应；
//! 参数原样转发给 `file` 的动词实现。

use crate::file::io::path::Target;
use crate::file::spec::{VERBS, Verb, VerbInfo};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

/// 一个别名文件对象：base 目录里的命名文件，或匿名文件。
#[derive(Clone, Debug)]
pub(crate) enum FileObject {
    Named(String),
    Anonymous,
}

impl FileObject {
    pub(crate) fn stem(&self) -> &str {
        match self {
            Self::Named(stem) => stem,
            Self::Anonymous => "",
        }
    }

    pub(crate) fn target(&self, layout: &PathLayout) -> Target {
        Target::for_stem(layout, self.stem())
    }

    /// 对象帮助与提示里的规范入口写法，不随挂载位置变化。
    pub(crate) fn invocation(&self) -> String {
        match self {
            Self::Named(stem) => format!("ref.{stem}"),
            Self::Anonymous => "alias.anon".to_string(),
        }
    }
}

/// 文件对象的方法：`file` 的动词加上 `help`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileCommand {
    Verb(Verb),
    Help,
}

pub(crate) enum CommandMatch {
    One(FileCommand),
    Many(Vec<&'static str>),
    None,
}

const HELP_NAME: &str = "help";
const HELP_DESCRIPTION: &str = "Show this alias file's commands";
const HELP_DESCRIPTION_ZH: &str = "显示这个别名文件的命令";

/// 对象模式下可用的文件命令名（动词顺序 + `help`）。
pub(crate) fn command_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = VERBS.iter().map(|info| info.name).collect();
    names.push(HELP_NAME);
    names
}

/// 按对象成员规则匹配命令：全名精确优先，没命中再按最小唯一前缀。
pub(crate) fn match_command(segment: &str) -> CommandMatch {
    if segment == HELP_NAME {
        return CommandMatch::One(FileCommand::Help);
    }
    if let Some(info) = VERBS.iter().find(|info| info.name == segment) {
        return CommandMatch::One(FileCommand::Verb(info.verb));
    }
    let hits: Vec<&'static str> = command_names()
        .into_iter()
        .filter(|name| name.starts_with(segment))
        .collect();
    match hits.as_slice() {
        [] => CommandMatch::None,
        [name] => CommandMatch::One(command_by_name(name)),
        _ => CommandMatch::Many(hits),
    }
}

fn command_by_name(name: &str) -> FileCommand {
    if name == HELP_NAME {
        return FileCommand::Help;
    }
    VERBS
        .iter()
        .find(|info| info.name == name)
        .map(|info| FileCommand::Verb(info.verb))
        .unwrap_or(FileCommand::Help)
}

fn verb_info(verb: Verb) -> Option<&'static VerbInfo> {
    VERBS.iter().find(|info| info.verb == verb)
}

pub(crate) fn command_name(command: FileCommand) -> &'static str {
    match command {
        FileCommand::Verb(verb) => verb_info(verb).map_or("", |info| info.name),
        FileCommand::Help => HELP_NAME,
    }
}

/// 命令说明：对象帮助与补全共用。
pub(crate) fn command_description(command: FileCommand) -> &'static str {
    match command {
        FileCommand::Verb(verb) => verb_info(verb).map_or("", |info| info.description.get()),
        FileCommand::Help => crate::i18n::tr!(HELP_DESCRIPTION, HELP_DESCRIPTION_ZH),
    }
}

/// 按命令名取说明；只认精确名称。
pub(crate) fn describe_command(name: &str) -> Option<&'static str> {
    match match_command(name) {
        CommandMatch::One(command) if command_name(command) == name => {
            Some(command_description(command))
        }
        _ => None,
    }
}

/// 执行文件对象命令：`help` 输出对象帮助（静态签名列表），动词参数原样转发。
pub(crate) fn run_command(
    object: &FileObject,
    command: FileCommand,
    args: &[String],
    layout: &PathLayout,
) -> CommandResult {
    let target = object.target(layout);
    match command {
        FileCommand::Help => {
            if !args.is_empty() {
                return Err(help_rejects_arguments(&object.invocation(), args));
            }
            let text = super::help::render_file_object(&object.invocation());
            crate::utils::io::write_stdout(text.as_bytes())?;
        }
        FileCommand::Verb(verb) => {
            if args.iter().any(|arg| crate::file::spec::is_help_flag(arg)) {
                let name = command_name(command).to_string();
                crate::file::dispatch_verb(&target, Verb::Help, &[name], layout)?;
            } else {
                crate::file::dispatch_verb(&target, verb, args, layout)?;
            }
        }
    }
    Ok(Outcome::Done)
}

/// `ref.<name>.help` 不接受参数；详细选项看对应命令的 `-h`。
fn help_rejects_arguments(invocation: &str, args: &[String]) -> String {
    let path = format!("{invocation}.help");
    let Err(error) = crate::object::params::parse(&path, crate::object::params::NO_PARAMS, args)
    else {
        unreachable!("NO_PARAMS rejects any argument");
    };
    let hint = match args {
        [arg] => match match_command(arg) {
            CommandMatch::One(command) => {
                format!("byk {invocation}.{} -h", command_name(command))
            }
            _ => format!("byk {invocation}.<command> -h"),
        },
        _ => format!("byk {invocation}.<command> -h"),
    };
    format!(
        "{error}\n{}",
        crate::i18n::trf!(
            "Hint: run `{}` for details",
            "提示：运行 `{}` 查看详情",
            hint
        )
    )
}
