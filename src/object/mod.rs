//! 对象路由：`byk cli.<object>...` 按点下钻。
//!
//! 只有第一个 token 的点式路径会进这里；第一段必须是已登记的全局对象。
//! 节点统一为「属性表 + 可选的可调用行为」：函数本身也可以是对象（带子属性），
//! 所以不区分对象节点和方法节点。对象树与别名查找、引用体系互不相干。

pub(crate) mod alias;
pub(crate) mod alias_anon;
pub(crate) mod alias_base;
pub(crate) mod alias_paths;
pub(crate) mod alias_ref;
pub(crate) mod alias_run;
pub(crate) mod check;
pub(crate) mod command;
pub(crate) mod completion;
pub(crate) mod file;
pub(crate) mod hash;
pub(crate) mod help;
pub(crate) mod lang;
pub(crate) mod list;
pub(crate) mod main;
pub(crate) mod params;
pub(crate) mod paths;
pub(crate) mod preview;
pub(crate) mod proxy;
pub(crate) mod ref_file;
pub(crate) mod resolve;
pub(crate) mod setting;
pub(crate) mod skill;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::outcome::CommandResult;
use params::{Param, Parsed};

/// 可调用行为：参数表与执行函数。帮助签名与参数解析共用同一份参数声明。
pub(crate) struct Callable {
    pub(crate) params: &'static [Param],
    pub(crate) run: fn(&Parsed, &PathLayout) -> CommandResult,
}

/// 一个全局对象节点：名字、说明、可选的调用行为、属性表。
pub(crate) struct Node {
    pub(crate) name: &'static str,
    pub(crate) description: Text,
    pub(crate) call: Option<Callable>,
    pub(crate) children: &'static [&'static Node],
}

static HELP: Node = Node {
    name: "help",
    description: Text::new("Print this help", "打印当前帮助信息"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: help::run,
    }),
    children: &[],
};

pub(crate) static MAIN: Node = Node {
    name: "main",
    description: Text::new(
        "Run the CLI with the given arguments; same as byk <args>",
        "运行 byk 命令行；等价于 byk <args>",
    ),
    call: Some(Callable {
        params: main::PARAMS,
        run: main::run,
    }),
    children: &[],
};

pub(crate) static RESOLVE: Node = Node {
    name: "resolve",
    description: Text::new(
        "Resolve an alias in one alias file without running it\npath: alias file path; .byk.json may be omitted, and a directory means its .byk.json\nargs: alias path and arguments",
        "解析一个别名文件里的别名但不执行\npath：别名文件路径，可省略 .byk.json，目录表示其下的 .byk.json\nargs：别名路径与参数",
    ),
    call: Some(Callable {
        params: resolve::PARAMS,
        run: resolve::run,
    }),
    children: &[],
};

/// `cli.alias.preview`：参数与 `byk <args>` 相同，只输出解析结果不执行。
pub(crate) static ALIAS_PREVIEW: Node = Node {
    name: "preview",
    description: Text::new(
        "Resolve what byk <args> would run, without running it\nargs: same as byk <args>; routes that are not aliases print the JSON string \"not an alias\"",
        "解析 byk <args> 会执行什么，但不执行\nargs：与 byk <args> 相同；非别名路由输出 JSON 字符串 \"not an alias\"",
    ),
    call: Some(Callable {
        params: preview::PARAMS,
        run: preview::run,
    }),
    children: &[],
};

static ALIAS_LIST: Node = Node {
    name: "list",
    description: Text::new(
        "List aliases in the merge space\nlimit: keep only the first limit entries",
        "列出合并空间里的别名\nlimit：只保留前 limit 个条目",
    ),
    call: Some(Callable {
        params: list::PARAMS,
        run: list::run,
    }),
    children: &[],
};

pub(crate) static ALIAS_PATHS: Node = Node {
    name: "paths",
    description: Text::new(
        "Print paths of alias files in a directory\npath: directory to scan, or a file whose directory is scanned (default: the alias base directory)\nformat: text prints text, json prints JSON",
        "打印一个目录中的别名文件路径\npath：要扫描的目录，或文件（扫描其所在目录，默认别名基础目录）\nformat：text 输出文本，json 输出 JSON",
    ),
    call: Some(Callable {
        params: alias_paths::PARAMS,
        run: alias_paths::run,
    }),
    children: &[],
};

pub(crate) static ALIAS_FILE: Node = Node {
    name: "file",
    description: Text::new(
        "Edit alias files (create, update, remove, clone, merge, etc.)\nUse --help to see the command-line arguments",
        "编辑别名文件（创建、修改、删除、复制、合并等）\n使用 --help 选项查看命令行参数",
    ),
    call: Some(Callable {
        params: file::PARAMS,
        run: file::run,
    }),
    children: &[],
};

pub(crate) static ALIAS_RUN: Node = Node {
    name: "run",
    description: Text::new(
        "Run an alias from one alias file\npath: alias file path; .byk.json may be omitted, and a directory means its .byk.json\nargs: alias path and arguments",
        "在一个别名文件里运行别名\npath：别名文件路径，可省略 .byk.json，目录表示其下的 .byk.json\nargs：别名路径与参数",
    ),
    call: Some(Callable {
        params: alias_run::PARAMS,
        run: alias_run::run,
    }),
    children: &[],
};

/// `ref` / `alias.ref`：按文件名主干引用别名基础目录里的别名文件。
///
/// 自身是对象（不可调用、没有 help 函数）；子节点由 base 目录里的文件在运行时决定，
/// 不在静态 `children` 里，dispatch 与补全遇到它之后的一段时单独解析成 stem。
pub(crate) static REF: Node = Node {
    name: "ref",
    description: Text::new(
        "Access alias files in the alias base directory through ref\nref.<name> runs <name>.byk.json",
        "通过 ref 访问别名基础目录下的别名文件\nref.<name> 运行 <name>.byk.json",
    ),
    call: None,
    children: &[],
};

/// `alias.anon`：运行别名基础目录下匿名文件里的别名。
pub(crate) static ALIAS_ANON: Node = Node {
    name: "anon",
    description: Text::new(
        "Run an alias from the anonymous alias file in the base directory",
        "运行别名基础目录下匿名文件里的别名",
    ),
    call: Some(Callable {
        params: alias_anon::PARAMS,
        run: alias_anon::run,
    }),
    children: &[],
};

static LANG: Node = Node {
    name: "lang",
    description: Text::new(
        "Show or set the display language\nWith no argument, prints the current value",
        "查看和设置当前显示语言\n无参数时，打印当前值",
    ),
    call: Some(Callable {
        params: lang::PARAMS,
        run: lang::run,
    }),
    children: &[],
};

pub(crate) static ALIAS_BASE: Node = Node {
    name: "base",
    description: Text::new(
        "Show or set the alias base directory\nThe merge space scans only this directory; with no argument, prints the current value\npath: directory to use as the alias base (default: ~/.byk/alias)",
        "查看或设置别名基础目录\n合并空间只扫描这个目录；无参数时打印当前值\npath：作为别名基础目录的目录（默认 ~/.byk/alias）",
    ),
    call: Some(Callable {
        params: alias_base::PARAMS,
        run: alias_base::run,
    }),
    children: &[],
};

pub(crate) static CHECK: Node = Node {
    name: "check",
    description: Text::new(
        "Check alias files for problems; exits 1 when there are problems\npath: directory to check, or a file whose directory is checked (default: alias base directory)\nformat: text prints the text report, json prints JSON",
        "检查别名文件的问题；有问题时退出 1\npath：要检查的目录，或文件（检查其所在目录，默认别名基础目录）\nformat：text 输出文本报告，json 输出 JSON",
    ),
    call: Some(Callable {
        params: check::PARAMS,
        run: check::run,
    }),
    children: &[],
};

static PATHS: Node = Node {
    name: "paths",
    description: Text::new(
        "Print paths of CLI-related directories and files",
        "打印 CLI 相关的目录和文件路径",
    ),
    call: Some(Callable {
        params: paths::PARAMS,
        run: paths::run,
    }),
    children: &[],
};

/// `cli.completion`：shell 补全对象。自身不可调用，只有函数属性。
pub(crate) static COMPLETION: Node = Node {
    name: "completion",
    description: Text::new("Shell completion object", "shell 补全对象"),
    call: None,
    children: &[
        &COMPLETION_HELP,
        &COMPLETION_STATUS,
        &COMPLETION_INSTALL,
        &COMPLETION_UNINSTALL,
        &COMPLETION_CANDIDATES,
        &COMPLETION_SCRIPT,
    ],
};

static COMPLETION_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: completion::help,
    }),
    children: &[],
};

static COMPLETION_STATUS: Node = Node {
    name: "status",
    description: Text::new("Show the current completion status", "查看当前补全状态"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: completion::status,
    }),
    children: &[],
};

static COMPLETION_INSTALL: Node = Node {
    name: "install",
    description: Text::new(
        "Install shell completion into the current shell's startup file",
        "把 shell 补全装进当前 shell 的启动文件",
    ),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: completion::install,
    }),
    children: &[],
};

static COMPLETION_UNINSTALL: Node = Node {
    name: "uninstall",
    description: Text::new(
        "Remove shell completion from the current shell's startup file",
        "从当前 shell 的启动文件移除 shell 补全",
    ),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: completion::uninstall,
    }),
    children: &[],
};

static COMPLETION_CANDIDATES: Node = Node {
    name: "candidates",
    description: Text::new(
        "Print completion candidates for the generated scripts\nUse --help to see the command-line arguments",
        "为生成的补全脚本输出候选\n使用 --help 选项查看命令行参数",
    ),
    call: Some(Callable {
        params: completion::CANDIDATES_PARAMS,
        run: completion::candidates,
    }),
    children: &[],
};

static COMPLETION_SCRIPT: Node = Node {
    name: "script",
    description: Text::new(
        "Print the registration script for a shell",
        "输出 shell 脚本",
    ),
    call: Some(Callable {
        params: completion::SCRIPT_PARAMS,
        run: completion::script,
    }),
    children: &[],
};

/// `cli.skill`：内嵌 agent skill 对象。自身不可调用，只有函数属性。
pub(crate) static SKILL: Node = Node {
    name: "skill",
    description: Text::new(
        "Agent skill object (byk-use)",
        "agent skill 对象（byk-use）",
    ),
    call: None,
    children: &[&SKILL_HELP, &SKILL_INSTALL, &SKILL_PRINT],
};

static SKILL_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: skill::help,
    }),
    children: &[],
};

pub(crate) static SKILL_INSTALL: Node = Node {
    name: "install",
    description: Text::new(
        "Install the embedded byk-use skill into a directory\npath: target directory, e.g. ~/.claude/skills\nforce: overwrite files not generated by byk or follow symlinks",
        "把内嵌的 byk-use skill 装进指定目录\npath：目标目录，如 ~/.claude/skills\nforce：覆盖不是 byk 生成的文件，或跟随符号链接",
    ),
    call: Some(Callable {
        params: skill::INSTALL_PARAMS,
        run: skill::install,
    }),
    children: &[],
};

static SKILL_PRINT: Node = Node {
    name: "print",
    description: Text::new(
        "Print the embedded byk-use skill to stdout",
        "把内嵌的 byk-use skill 打印到 stdout",
    ),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: skill::print,
    }),
    children: &[],
};

/// `cli.command`：命令行函数对象。自身不可调用；除 `help` 外子属性都是命令行函数。
pub(crate) static COMMAND: Node = Node {
    name: "command",
    description: Text::new("Command-line command wrappers", "命令行命令封装"),
    call: None,
    children: &[&COMMAND_HELP, &COMMAND_CURL],
};

static COMMAND_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: command::help,
    }),
    children: &[],
};

pub(crate) static COMMAND_CURL: Node = Node {
    name: "curl",
    description: Text::new(
        "Run curl with byk's proxy settings",
        "按 byk 的代理设置运行 curl",
    ),
    call: Some(Callable {
        params: command::CURL_PARAMS,
        run: command::curl,
    }),
    children: &[],
};

/// `cli.proxy`：网络代理设置对象。自身不可调用，只有函数属性。
pub(crate) static PROXY: Node = Node {
    name: "proxy",
    description: Text::new("Network proxy settings", "网络代理设置"),
    call: None,
    children: &[&PROXY_HELP, &PROXY_GITHUB],
};

static PROXY_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: proxy::help,
    }),
    children: &[],
};

static PROXY_GITHUB: Node = Node {
    name: "github",
    description: Text::new(
        "Show or set how byk reaches GitHub files\nWith no argument, prints the current value\nmode: direct connects directly, ghproxy goes through the gh-proxy mirror (usable in mainland China)",
        "查看或设置 byk 获取 GitHub 文件的方式\n无参数时，打印当前值\nmode：direct 直连，ghproxy 走 gh-proxy 镜像（中国大陆可用）",
    ),
    call: Some(Callable {
        params: proxy::GITHUB_PARAMS,
        run: proxy::github,
    }),
    children: &[],
};

/// `cli.hash`：完整性哈希锁对象。自身不可调用，只有函数属性。
pub(crate) static HASH: Node = Node {
    name: "hash",
    description: Text::new(
        "Integrity hash lock object (defaults to the alias base directory)",
        "完整性哈希锁对象（默认作用于别名基础目录）",
    ),
    call: None,
    children: &[
        &HASH_HELP,
        &HASH_STATUS,
        &HASH_LOCK,
        &HASH_UPDATE,
        &HASH_REMOVE,
        &HASH_VERIFY,
    ],
};

static HASH_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: hash::help,
    }),
    children: &[],
};

pub(crate) static HASH_STATUS: Node = Node {
    name: "status",
    description: Text::new(
        "Show a directory's hash lock status\npath: directory to inspect (default: the alias base directory)",
        "查看指定目录的哈希锁状态\npath：要查看的目录（默认别名基础目录）",
    ),
    call: Some(Callable {
        params: hash::PATH_ONLY_PARAMS,
        run: hash::status,
    }),
    children: &[],
};

pub(crate) static HASH_LOCK: Node = Node {
    name: "lock",
    description: Text::new(
        "Create the hash lock file in a directory\npath: directory to lock (default: the alias base directory)",
        "在指定目录创建哈希锁文件\npath：要锁定的目录（默认别名基础目录）",
    ),
    call: Some(Callable {
        params: hash::PATH_ONLY_PARAMS,
        run: hash::lock,
    }),
    children: &[],
};

pub(crate) static HASH_UPDATE: Node = Node {
    name: "update",
    description: Text::new(
        "Rebuild a directory's hash lock file from the current alias files\npath: directory to update (default: the alias base directory)\nyes: skip confirmation",
        "按当前别名文件重建指定目录的哈希锁文件\npath：要更新的目录（默认别名基础目录）\nyes：跳过确认",
    ),
    call: Some(Callable {
        params: hash::UPDATE_PARAMS,
        run: hash::update,
    }),
    children: &[],
};

pub(crate) static HASH_REMOVE: Node = Node {
    name: "remove",
    description: Text::new(
        "Delete a directory's hash lock file\npath: directory to unlock (default: the alias base directory)\nyes: skip confirmation",
        "删除指定目录的哈希锁文件\npath：要解除锁定的目录（默认别名基础目录）\nyes：跳过确认",
    ),
    call: Some(Callable {
        params: hash::REMOVE_PARAMS,
        run: hash::remove,
    }),
    children: &[],
};

pub(crate) static HASH_VERIFY: Node = Node {
    name: "verify",
    description: Text::new(
        "Verify a directory's alias files and print lock details\npath: directory to verify (default: the alias base directory)",
        "校验指定目录的别名文件并打印锁详情\npath：要校验的目录（默认别名基础目录）",
    ),
    call: Some(Callable {
        params: hash::PATH_ONLY_PARAMS,
        run: hash::verify,
    }),
    children: &[],
};

/// `cli.alias`：别名相关操作对象。自身不可调用，只有函数属性。
pub(crate) static ALIAS: Node = Node {
    name: "alias",
    description: Text::new("Manage aliases", "管理别名"),
    call: None,
    children: &[
        &ALIAS_HELP,
        &ALIAS_BASE,
        &CHECK,
        &RESOLVE,
        &ALIAS_PREVIEW,
        &ALIAS_LIST,
        &ALIAS_PATHS,
        &ALIAS_FILE,
        &ALIAS_RUN,
        &REF,
        &ALIAS_ANON,
    ],
};

static ALIAS_HELP: Node = Node {
    name: "help",
    description: Text::new("Print the current help", "打印当前的帮助"),
    call: Some(Callable {
        params: params::NO_PARAMS,
        run: alias::help,
    }),
    children: &[],
};

/// `cli` 对象；唯一的根对象。它自身不可调用，只有属性。
pub(crate) static CLI: Node = Node {
    name: "cli",
    description: Text::new("byk's built-in objects", "byk 的内置对象"),
    call: None,
    children: &[
        &HELP,
        &MAIN,
        &LANG,
        &PATHS,
        &COMPLETION,
        &SKILL,
        &COMMAND,
        &PROXY,
        &HASH,
        &ALIAS,
    ],
};

/// 全局对象表；顺序即错误提示里的可选列表。
pub(crate) static ROOTS: &[&Node] = &[&CLI, &ALIAS, &REF];

/// 一段名字的匹配结果：精确或唯一前缀命中、多个前缀候选、完全没命中。
pub(crate) enum Match {
    One(&'static Node),
    Many(Vec<&'static str>),
    None,
}

/// 每层的命名解析：全名精确优先，没命中再按最小唯一前缀。
///
/// 与 `-c` 的 `resolve_name` 同一套规矩：写了全名就命中自己；前缀只有唯一
/// 候选才命中，多个候选报歧义，零个候选报未知。
pub(crate) fn match_node(nodes: &[&'static Node], segment: &str) -> Match {
    if let Some(node) = nodes.iter().copied().find(|node| node.name == segment) {
        return Match::One(node);
    }
    let mut hits = nodes.iter().filter(|node| node.name.starts_with(segment));
    match (hits.next(), hits.next()) {
        (Some(first), None) => Match::One(first),
        (Some(_), Some(_)) => Match::Many(
            nodes
                .iter()
                .filter(|node| node.name.starts_with(segment))
                .map(|node| node.name)
                .collect(),
        ),
        _ => Match::None,
    }
}

/// 对象参数的布尔解析：`true` / `false` 或整数（`0` 为 false，非零为 true）。
pub(crate) fn parse_bool(token: &str) -> Option<bool> {
    match token {
        "true" => Some(true),
        "false" => Some(false),
        other => other.parse::<i64>().ok().map(|number| number != 0),
    }
}

/// 两个对象路径是否指向同一个节点：两边都按逐段解析（全名优先、唯一前缀）找到节点，
/// 节点相同才算相等（`alias.check` 与 `cli.alias.check` 是同一节点）；歧义、未知、空段都算不相等。
pub(crate) fn same_object(left: &str, right: &str) -> bool {
    match (resolve_node(left), resolve_node(right)) {
        (Some(left), Some(right)) => std::ptr::eq(left, right),
        _ => false,
    }
}

/// 按对象路径找到节点；解析不了返回 `None`。
pub(crate) fn resolve_node(input: &str) -> Option<&'static Node> {
    let segments: Vec<&str> = input.split('.').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    let mut current = match match_node(ROOTS, segments[0]) {
        Match::One(node) => node,
        _ => return None,
    };
    for segment in &segments[1..] {
        match match_node(current.children, segment) {
            Match::One(child) => current = child,
            _ => return None,
        }
    }
    Some(current)
}

/// 剥掉 argv 开头连续的 `cli.main`（含 `c.ma` 等前缀写法）；遇到第一个不匹配就停。
pub(crate) fn strip_main_prefix(args: &[String]) -> &[String] {
    let mut rest = args;
    while let Some(first) = rest.first() {
        if same_object(first, "cli.main") {
            rest = &rest[1..];
        } else {
            break;
        }
    }
    rest
}

/// 按点拆分后的路径下钻并执行；`segments` 至少有一段。
pub(crate) fn run(segments: &[String], args: &[String], layout: &PathLayout) -> CommandResult {
    dispatch(ROOTS, segments, args, layout)
}

fn dispatch(
    roots: &'static [&'static Node],
    segments: &[String],
    args: &[String],
    layout: &PathLayout,
) -> CommandResult {
    let Some(first) = segments.first() else {
        return Err(tr!("Missing object name", "缺少对象名").to_string());
    };
    if first.is_empty() {
        return Err(trf!(
            "Missing object name before .\nAvailable objects: {}",
            "点前面缺少对象名\n可用对象：{}",
            available(roots)
        ));
    }
    let mut current = match match_node(roots, first) {
        Match::One(node) => node,
        Match::Many(matches) => return Err(ambiguous_object(first, &matches)),
        Match::None => {
            return Err(trf!(
                "Unknown object: {}\nAvailable objects: {}",
                "未知对象：{}\n可用对象：{}",
                first,
                available(roots)
            ));
        }
    };
    // 规范路径：报错与提示一律用解析后的全名，不把用户敲的缩写带进文案。
    let mut path: Vec<&'static str> = vec![current.name];

    let mut index = 1;
    while let Some(segment) = segments.get(index) {
        if std::ptr::eq(current, &REF) {
            return dispatch_ref(&path, segment, &segments[index + 1..], args, layout);
        }
        if std::ptr::eq(current, &ALIAS_ANON) {
            return dispatch_file_object_command(
                &ref_file::FileObject::Anonymous,
                &path.join("."),
                &segments[index..],
                args,
                layout,
            );
        }
        if segment.is_empty() {
            return Err(missing_property_name(&path.join("."), current.children));
        }
        match match_node(current.children, segment) {
            Match::One(child) => {
                current = child;
                path.push(child.name);
            }
            Match::Many(matches) => {
                return Err(ambiguous_property(segment, &path.join("."), &matches));
            }
            Match::None => {
                return Err(unknown_property(
                    segment,
                    &path.join("."),
                    current.children,
                    current.call.is_some(),
                ));
            }
        }
        index += 1;
    }

    match &current.call {
        Some(callable) => {
            let full_path = path.join(".");
            let parsed = params::parse(&full_path, callable.params, args)?;
            (callable.run)(&parsed, layout)
        }
        None => Err(not_a_function(&path.join("."), current.children)),
    }
}

/// `ref` 下的动态段：下一段是 base 目录里的文件名主干；再下一段是文件对象命令。
fn dispatch_ref(
    path: &[&'static str],
    stem: &str,
    rest_segments: &[String],
    args: &[String],
    layout: &PathLayout,
) -> CommandResult {
    let parent = path.join(".");
    if stem.is_empty() {
        return Err(missing_property_name(&parent, &[]));
    }
    if !crate::resolve::validate_filename(stem) {
        return Err(crate::file::spec::invalid_stem_message(stem));
    }
    if rest_segments.is_empty() {
        return alias_ref::run_stem(stem, args, layout);
    }
    let object = ref_file::FileObject::Named(stem.to_string());
    let object_path = format!("{parent}.{stem}");
    dispatch_file_object_command(&object, &object_path, rest_segments, args, layout)
}

/// 文件对象下的命令段：`ref.<name>.<command>` / `alias.anon.<command>`。
fn dispatch_file_object_command(
    object: &ref_file::FileObject,
    object_path: &str,
    segments: &[String],
    args: &[String],
    layout: &PathLayout,
) -> CommandResult {
    let Some(segment) = segments.first() else {
        return Err(missing_property_name(object_path, &[]));
    };
    if segment.is_empty() {
        return Err(missing_property_name(object_path, &[]));
    }
    let command = match ref_file::match_command(segment) {
        ref_file::CommandMatch::One(command) => command,
        ref_file::CommandMatch::Many(matches) => {
            return Err(ambiguous_property(segment, object_path, &matches));
        }
        ref_file::CommandMatch::None => {
            return Err(unknown_property_names(
                segment,
                object_path,
                &ref_file::command_names(),
                true,
            ));
        }
    };
    let command_path = format!("{object_path}.{}", ref_file::command_name(command));
    if let Some(next) = segments.get(1) {
        if next.is_empty() {
            return Err(missing_property_name(&command_path, &[]));
        }
        return Err(unknown_property(next, &command_path, &[], true));
    }
    ref_file::run_command(object, command, args, layout)
}

/// 点路径落在文件对象上时的目标：`ref.<name>` / `alias.anon` 或带命令。
pub(crate) enum FileObjectPath {
    File(ref_file::FileObject),
    Command(ref_file::FileObject, ref_file::FileCommand),
}

/// 按与 dispatch 相同的匹配规则解析文件对象路径；不是文件对象路径返回 `None`。
pub(crate) fn resolve_file_object_path(segments: &[String]) -> Option<FileObjectPath> {
    if segments.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    let mut current = match match_node(ROOTS, segments.first()?) {
        Match::One(node) => node,
        _ => return None,
    };
    let mut iter = segments.iter().skip(1);
    loop {
        if std::ptr::eq(current, &REF) {
            let stem = iter.next()?;
            if !crate::resolve::validate_filename(stem) {
                return None;
            }
            let object = ref_file::FileObject::Named(stem.clone());
            return match iter.next() {
                None => Some(FileObjectPath::File(object)),
                Some(segment) => {
                    if iter.next().is_some() {
                        return None;
                    }
                    match ref_file::match_command(segment) {
                        ref_file::CommandMatch::One(command) => {
                            Some(FileObjectPath::Command(object, command))
                        }
                        _ => None,
                    }
                }
            };
        }
        if std::ptr::eq(current, &ALIAS_ANON) {
            let object = ref_file::FileObject::Anonymous;
            return match iter.next() {
                None => Some(FileObjectPath::File(object)),
                Some(segment) => {
                    if iter.next().is_some() {
                        return None;
                    }
                    match ref_file::match_command(segment) {
                        ref_file::CommandMatch::One(command) => {
                            Some(FileObjectPath::Command(object, command))
                        }
                        _ => None,
                    }
                }
            };
        }
        let segment = iter.next()?;
        match match_node(current.children, segment) {
            Match::One(child) => current = child,
            _ => return None,
        }
    }
}

fn available(nodes: &[&Node]) -> String {
    nodes
        .iter()
        .map(|node| node.name)
        .collect::<Vec<_>>()
        .join(", ")
}

fn missing_property_name(parent: &str, children: &[&Node]) -> String {
    if children.is_empty() {
        trf!(
            "Missing property name after {parent}.",
            "{parent}. 后面缺少属性名"
        )
    } else {
        trf!(
            "Missing property name after {parent}.\nAvailable properties: {}",
            "{parent}. 后面缺少属性名\n可用属性：{}",
            available(children)
        )
    }
}

fn ambiguous_object(name: &str, matches: &[&str]) -> String {
    trf!(
        "Ambiguous object: {}\nMatches: {}\nHint: write the full name",
        "对象有歧义：{}\n匹配：{}\n提示：写出完整名称",
        name,
        matches.join(", ")
    )
}

fn ambiguous_property(name: &str, parent: &str, matches: &[&str]) -> String {
    trf!(
        "Ambiguous property: {} (on {})\nMatches: {}\nHint: write the full name",
        "属性有歧义：{}（在 {} 上）\n匹配：{}\n提示：写出完整名称",
        name,
        parent,
        matches.join(", ")
    )
}

fn unknown_property(name: &str, parent: &str, children: &[&Node], callable: bool) -> String {
    if children.is_empty() {
        unknown_property_without_children(name, parent, callable)
    } else {
        let names: Vec<&str> = children.iter().map(|node| node.name).collect();
        unknown_property_names(name, parent, &names, callable)
    }
}

fn unknown_property_names(name: &str, parent: &str, names: &[&str], callable: bool) -> String {
    if names.is_empty() {
        unknown_property_without_children(name, parent, callable)
    } else {
        trf!(
            "Unknown property: {} (on {})\nAvailable properties: {}",
            "未知属性：{}（在 {} 上）\n可用属性：{}",
            name,
            parent,
            names.join(", ")
        )
    }
}

fn unknown_property_without_children(name: &str, parent: &str, callable: bool) -> String {
    if callable {
        trf!(
            "Unknown property: {} (on {})\nHint: {} has no properties; write arguments after a space",
            "未知属性：{}（在 {} 上）\n提示：{} 没有属性；参数请写在空格后面",
            name,
            parent,
            parent
        )
    } else {
        trf!(
            "Unknown property: {} (on {})",
            "未知属性：{}（在 {} 上）",
            name,
            parent
        )
    }
}

fn not_a_function(path: &str, children: &[&Node]) -> String {
    // 对象自己带 help 函数时，别再铺一长串完整路径，直接指向它的帮助入口
    if children.iter().any(|child| child.name == "help") {
        let object = path.rsplit('.').next().unwrap_or(path);
        return trf!(
            "{} is an object, not a function\nUse {}.help to see the available properties",
            "{} 是对象，不是函数\n使用 {}.help 查看可用属性",
            path,
            object
        );
    }
    let available: Vec<String> = children
        .iter()
        .map(|child| format!("{path}.{}", child.name))
        .collect();
    if available.is_empty() {
        trf!(
            "{} is an object, not a function",
            "{} 是对象，不是函数",
            path
        )
    } else {
        trf!(
            "{} is an object, not a function\nAvailable properties: {}",
            "{} 是对象，不是函数\n可用属性：{}",
            path,
            available.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::Outcome;

    fn layout() -> PathLayout {
        PathLayout::from_dirs(
            std::env::temp_dir().join("byk-object-test-root"),
            std::env::temp_dir().join("byk-object-test-alias"),
        )
    }

    fn noop(_: &Parsed, _: &PathLayout) -> CommandResult {
        Ok(Outcome::Done)
    }

    static NOOP: Node = Node {
        name: "run",
        description: Text::new("Do nothing", "什么也不做"),
        call: Some(Callable {
            params: params::NO_PARAMS,
            run: noop,
        }),
        children: &[],
    };
    static GROUP: Node = Node {
        name: "group",
        description: Text::new("An object without a call", "不可调用的对象"),
        call: None,
        children: &[&NOOP],
    };
    static HELLO: Node = Node {
        name: "hello",
        description: Text::new("Callable with properties", "带属性的函数"),
        call: Some(Callable {
            params: params::NO_PARAMS,
            run: noop,
        }),
        children: &[&NOOP],
    };
    static SAMPLE_ROOTS: &[&Node] = &[&Node {
        name: "cli",
        description: Text::new("byk's built-in objects", "byk 的内置对象"),
        call: None,
        children: &[&GROUP, &HELLO],
    }];

    fn fail(_: &Parsed, _: &PathLayout) -> CommandResult {
        Err("runner".to_string())
    }

    static RUN: Node = Node {
        name: "run",
        description: Text::new("Do nothing", "什么也不做"),
        call: Some(Callable {
            params: params::NO_PARAMS,
            run: noop,
        }),
        children: &[],
    };
    static RUNNER: Node = Node {
        name: "runner",
        description: Text::new("Fail", "失败"),
        call: Some(Callable {
            params: params::NO_PARAMS,
            run: fail,
        }),
        children: &[],
    };
    static EXACT_GROUP: Node = Node {
        name: "exact",
        description: Text::new(
            "Group with an exact name and a longer prefix",
            "带精确名与更长前缀的组",
        ),
        call: None,
        children: &[&RUN, &RUNNER],
    };
    static EXACT_ROOTS: &[&Node] = &[&EXACT_GROUP];

    static WORK: Node = Node {
        name: "work",
        description: Text::new("Work", "work"),
        call: None,
        children: &[],
    };
    static WINDOW: Node = Node {
        name: "window",
        description: Text::new("Window", "window"),
        call: None,
        children: &[],
    };
    static TWO_ROOTS: &[&Node] = &[&WORK, &WINDOW];

    fn segments(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn unknown_root_object_lists_global_objects() {
        assert_eq!(
            run(&segments(&["dev", "lint"]), &[], &layout()).err(),
            Some("Unknown object: dev\nAvailable objects: cli, alias, ref".to_string())
        );
    }

    #[test]
    fn alias_is_also_a_top_level_object() {
        // 同一节点两处挂载：`alias.*` 与 `cli.alias.*` 等价。
        assert!(run(&segments(&["alias", "help"]), &[], &layout()).is_ok());
        assert!(run(&segments(&["a", "help"]), &[], &layout()).is_ok());
        assert_eq!(
            run(&segments(&["alias", "nope"]), &[], &layout()).err(),
            Some(
                "Unknown property: nope (on alias)\nAvailable properties: help, base, check, resolve, preview, list, paths, file, run, ref, anon"
                    .to_string()
            )
        );
    }

    #[test]
    fn unknown_child_reports_the_parent_and_available_properties() {
        assert_eq!(
            run(&segments(&["cli", "nope"]), &[], &layout()).err(),
            Some(
                "Unknown property: nope (on cli)\nAvailable properties: help, main, lang, paths, completion, skill, command, proxy, hash, alias"
                    .to_string()
            )
        );
    }

    #[test]
    fn empty_segment_after_a_dot_is_a_missing_property_name() {
        for parts in [&["cli", ""][..], &["cli", "", "x"][..]] {
            assert_eq!(
                run(&segments(parts), &[], &layout()).err(),
                Some(
                    "Missing property name after cli.\nAvailable properties: help, main, lang, paths, completion, skill, command, proxy, hash, alias"
                        .to_string()
                ),
                "{parts:?}"
            );
        }
    }

    #[test]
    fn empty_first_segment_is_a_missing_object_name() {
        assert_eq!(
            run(&segments(&["", "foo"]), &[], &layout()).err(),
            Some("Missing object name before .\nAvailable objects: cli, alias, ref".to_string())
        );
    }

    #[test]
    fn descending_past_a_function_points_at_the_missing_property() {
        assert_eq!(
            run(&segments(&["cli", "lang", "zh"]), &[], &layout()).err(),
            Some(
                "Unknown property: zh (on cli.lang)\nHint: cli.lang has no properties; write arguments after a space"
                    .to_string()
            )
        );
    }

    #[test]
    fn stopping_on_an_object_lists_full_property_paths() {
        assert_eq!(
            dispatch(SAMPLE_ROOTS, &segments(&["cli", "group"]), &[], &layout()).err(),
            Some(
                "cli.group is an object, not a function\nAvailable properties: cli.group.run"
                    .to_string()
            )
        );
    }

    #[test]
    fn stopping_on_completion_points_to_its_help() {
        assert_eq!(
            run(&segments(&["cli", "completion"]), &[], &layout()).err(),
            Some(
                "cli.completion is an object, not a function\nUse completion.help to see the available properties"
                    .to_string()
            )
        );
    }

    #[test]
    fn unique_prefixes_resolve_at_every_level() {
        assert!(dispatch(SAMPLE_ROOTS, &segments(&["c", "g", "r"]), &[], &layout()).is_ok());
        assert!(dispatch(SAMPLE_ROOTS, &segments(&["cl", "he", "r"]), &[], &layout()).is_ok());
    }

    #[test]
    fn an_exact_name_wins_over_longer_prefixes() {
        // `run` 精确命中 `run`，不会因为 `runner` 也以 run 开头而歧义。
        assert!(dispatch(EXACT_ROOTS, &segments(&["exact", "run"]), &[], &layout()).is_ok());
        assert_eq!(
            dispatch(EXACT_ROOTS, &segments(&["exact", "ru"]), &[], &layout()).err(),
            Some(
                "Ambiguous property: ru (on exact)\nMatches: run, runner\nHint: write the full name"
                    .to_string()
            )
        );
    }

    #[test]
    fn ambiguous_property_lists_the_candidates() {
        assert_eq!(
            run(&segments(&["cli", "c"]), &[], &layout()).err(),
            Some(
                "Ambiguous property: c (on cli)\nMatches: completion, command\nHint: write the full name"
                    .to_string()
            )
        );
    }

    #[test]
    fn ambiguous_object_lists_the_candidates() {
        assert_eq!(
            dispatch(TWO_ROOTS, &segments(&["w"]), &[], &layout()).err(),
            Some(
                "Ambiguous object: w\nMatches: work, window\nHint: write the full name".to_string()
            )
        );
    }

    #[test]
    fn error_paths_use_the_canonical_full_name() {
        assert_eq!(
            run(&segments(&["cli", "s", "nope"]), &[], &layout()).err(),
            Some(
                "Unknown property: nope (on cli.skill)\nAvailable properties: help, install, print"
                    .to_string()
            )
        );
        assert_eq!(
            run(&segments(&["c", "s", "h", "x"]), &[], &layout()).err(),
            Some(
                "Unknown property: x (on cli.skill.help)\nHint: cli.skill.help has no properties; write arguments after a space"
                    .to_string()
            )
        );
    }

    #[test]
    fn arguments_after_the_path_are_not_prefix_matched() {
        assert_eq!(
            run(&segments(&["cli", "he"]), &segments(&["h"]), &layout()).err(),
            Some("cli.help takes no arguments, got \"h\"".to_string())
        );
    }

    #[test]
    fn parse_bool_accepts_literals_and_numbers() {
        assert_eq!(parse_bool("true"), Some(true));
        assert_eq!(parse_bool("false"), Some(false));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("-2"), Some(true));
        assert_eq!(parse_bool("yes"), None);
        assert_eq!(parse_bool("1.5"), None);
    }

    #[test]
    fn same_object_resolves_exact_and_prefix_paths() {
        assert!(same_object("cli.main", "cli.main"));
        assert!(same_object("c.ma", "cli.main"));
        assert!(same_object("cli.m", "c.main"));
        assert!(same_object("cli.alias.check", "cli.alias.check"));
        assert!(same_object("c.a.c", "cli.alias.check"));
        assert!(same_object("alias.check", "cli.alias.check"));
        assert!(same_object("a.check", "alias.check"));
        assert!(!same_object("alias.main", "cli.main"));
        assert!(same_object("c.a.li", "cli.alias.list"));
        assert!(same_object("c.a.f", "cli.alias.file"));
        assert!(same_object("cli.alias.res", "cli.alias.resolve"));
        assert!(same_object("c.a.ru", "cli.alias.run"));
        assert!(!same_object("cli.alias.r", "cli.alias.resolve"));
        assert!(same_object("cli.alias.l", "cli.alias.list"));
        assert!(!same_object("cli.r", "cli.alias.resolve"));
        assert!(!same_object("main", "cli.main"));
        assert!(!same_object("cli.nope", "cli.main"));
        assert!(!same_object("cli..main", "cli.main"));
        assert!(!same_object("", "cli.main"));
    }

    #[test]
    fn strip_main_prefix_removes_only_leading_main_tokens() {
        let owned = |values: &[&str]| -> Vec<String> {
            values.iter().map(|value| value.to_string()).collect()
        };
        let stripped =
            |values: &[&str]| -> Vec<String> { strip_main_prefix(&owned(values)).to_vec() };

        assert_eq!(stripped(&["cli.main", "aaa"]), owned(&["aaa"]));
        assert_eq!(stripped(&["cli.main", "c.ma", "aaa"]), owned(&["aaa"]));
        assert_eq!(stripped(&["cli.main", "cli.main"]), owned(&[]));
        assert_eq!(
            stripped(&["echo", "cli.main"]),
            owned(&["echo", "cli.main"])
        );
        assert_eq!(
            stripped(&["--", "cli.main", "aaa"]),
            owned(&["--", "cli.main", "aaa"])
        );
    }

    #[test]
    fn callable_nodes_can_also_have_properties() {
        // 可调用 + 有子属性：路径走完会调用函数本身。
        assert!(dispatch(SAMPLE_ROOTS, &segments(&["cli", "hello"]), &[], &layout()).is_ok());
        // 继续下钻则访问它的子属性。
        assert!(
            dispatch(
                SAMPLE_ROOTS,
                &segments(&["cli", "hello", "run"]),
                &[],
                &layout()
            )
            .is_ok()
        );
        assert_eq!(
            dispatch(
                SAMPLE_ROOTS,
                &segments(&["cli", "hello", "nope"]),
                &[],
                &layout()
            )
            .err(),
            Some("Unknown property: nope (on cli.hello)\nAvailable properties: run".to_string())
        );
    }

    #[test]
    fn ref_is_an_object_with_dynamic_children() {
        assert_eq!(
            run(&segments(&["ref"]), &[], &layout()).err(),
            Some("ref is an object, not a function".to_string())
        );
        assert_eq!(
            run(&segments(&["alias", "ref"]), &[], &layout()).err(),
            Some("alias.ref is an object, not a function".to_string())
        );
        assert_eq!(
            run(&segments(&["ref", ""]), &[], &layout()).err(),
            Some("Missing property name after ref.".to_string())
        );
        assert_eq!(
            run(&segments(&["alias", "ref", ""]), &[], &layout()).err(),
            Some("Missing property name after alias.ref.".to_string())
        );
        assert_eq!(
            run(&segments(&["ref", "a/b"]), &[], &layout()).err(),
            Some(
                "Invalid file name: \"a/b\"\nHint: file name may contain only ASCII letters, digits, `-`, `_`, or CJK ideographs"
                    .to_string()
            )
        );
    }

    #[test]
    fn ref_file_object_lists_commands_for_unknown_or_ambiguous_segments() {
        assert_eq!(
            run(&segments(&["ref", "hello", "byk"]), &[], &layout()).err(),
            Some(
                "Unknown property: byk (on ref.hello)\nAvailable properties: init, destroy, clear, set, remove, json, path, rename, clone, merge, link, help"
                    .to_string()
            )
        );
        assert_eq!(
            run(&segments(&["ref", "hello", "c"]), &[], &layout()).err(),
            Some(
                "Ambiguous property: c (on ref.hello)\nMatches: clear, clone\nHint: write the full name"
                    .to_string()
            )
        );
        assert_eq!(
            run(&segments(&["alias", "anon", "bogus"]), &[], &layout()).err(),
            Some(
                "Unknown property: bogus (on alias.anon)\nAvailable properties: init, destroy, clear, set, remove, json, path, rename, clone, merge, link, help"
                    .to_string()
            )
        );
    }

    #[test]
    fn file_object_paths_resolve_files_and_commands() {
        let file_object = |value: FileObjectPath| match value {
            FileObjectPath::File(object) => format!("file:{:?}", object),
            FileObjectPath::Command(object, command) => {
                format!("command:{:?}:{:?}", object, command)
            }
        };

        assert_eq!(
            file_object(resolve_file_object_path(&segments(&["ref", "ops"])).unwrap()),
            "file:Named(\"ops\")"
        );
        assert_eq!(
            file_object(resolve_file_object_path(&segments(&["alias", "ref", "ops"])).unwrap()),
            "file:Named(\"ops\")"
        );
        assert_eq!(
            file_object(
                resolve_file_object_path(&segments(&["cli", "alias", "ref", "ops"])).unwrap()
            ),
            "file:Named(\"ops\")"
        );
        assert_eq!(
            file_object(resolve_file_object_path(&segments(&["alias", "anon"])).unwrap()),
            "file:Anonymous"
        );
        assert_eq!(
            file_object(resolve_file_object_path(&segments(&["ref", "ops", "set"])).unwrap()),
            "command:Named(\"ops\"):Verb(Set)"
        );
        assert_eq!(
            file_object(resolve_file_object_path(&segments(&["alias", "anon", "h"])).unwrap()),
            "command:Anonymous:Help"
        );
        assert!(resolve_file_object_path(&segments(&["ref"])).is_none());
        assert!(resolve_file_object_path(&segments(&["alias", "ref"])).is_none());
        assert!(resolve_file_object_path(&segments(&["ref", ""])).is_none());
        assert!(resolve_file_object_path(&segments(&["ref", "a/b"])).is_none());
        assert!(resolve_file_object_path(&segments(&["ref", "ops", "c"])).is_none());
        assert!(resolve_file_object_path(&segments(&["ref", "ops", "set", "x"])).is_none());
        assert!(resolve_file_object_path(&segments(&["alias", "run"])).is_none());
    }
}
