//! `byk .help`：帮助主题索引，以及命令与概念两类主题。
//!
//! 无参数（或 `-h`）列出全部主题；给一个主题时，内置命令走它自己的帮助页，
//! 概念打印这里的手写说明。主题名优先精确匹配，其次按唯一前缀解析；
//! 概念名不允许与内置命令重名（测试锁住）。

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::outcome::{CommandResult, Outcome};

/// 一个概念主题：名字、索引里的一句话说明、正文。
struct Concept {
    name: &'static str,
    description: Text,
    body: Text,
}

const CONCEPTS: &[Concept] = &[
    Concept {
        name: "domain",
        description: Text::new(
            "domains: work and alias, and file addresses",
            "域：work 与 alias，以及文件地址",
        ),
        body: Text::new(
            "\
A domain is the part before `@` in a file address; it decides which directory
an alias file is looked up in. There are exactly two, and neither can be
configured or moved:

  work@<name>    <name>.byk.json in the current directory; work@ is ./.byk.json
  alias@<name>   files under ~/.fcbyk/alias/; alias@ is ~/.fcbyk/alias/.byk.json

Address syntax DOMAIN@NAME:
  - the domain is mandatory; NAME may be empty (work@) for the anonymous file
  - a domain may be abbreviated to a unique prefix (w@, a@); file names never
  - a domain cannot contain `.`, so the first `.` after `@` starts a file method
    (byk alias@ops.set ...)
  - file names may contain letters, digits, `-`, `_`, and CJK characters only

Merging:
  - work and alias join the merged space; bare `byk <key>` scans both
  - when the hash lock is enabled, work leaves the merged space and bare calls
    scan only alias
  - a leaf defined by several files is a conflict; bare calls are refused until
    you pick one with a file address

To give an alias file outside these directories a global name, link it into the
alias directory: `byk alias@<name>.init --link <path>` or
`byk alias@<name>.link <path>`.",
            "\
域（domain）是文件地址里 @ 前面的部分，决定别名文件从哪个目录查找。
只有两个固定域，都不能改配置、不能改目录：

  work@<name>    当前目录下的 <name>.byk.json；work@ 指 ./.byk.json
  alias@<name>   ~/.fcbyk/alias/ 下的文件；alias@ 指 ~/.fcbyk/alias/.byk.json

地址写法 DOMAIN@NAME：
  - 域名不能省；NAME 可以为空（如 work@），表示该目录下的匿名 .byk.json
  - 域名可缩写成唯一前缀（w@、a@）；文件名永远不缩写
  - 域名不能含 `.`，所以 @ 后第一个 `.` 是文件方法分隔符（byk alias@ops.set ...）
  - 文件名只能含字母、数字、`-`、`_` 与中日韩字符

合并：
  - work 与 alias 参与合并空间，裸 byk <别名> 会同时查它们
  - 哈希锁开启后 work 退出合并空间，裸调用只查 alias
  - 同一个叶子被多个文件定义就是冲突，裸调用会被拦住，用文件地址指定其中一份

这两个目录之外的别名文件想要全局名字，就 link 进别名目录：
`byk alias@<名字>.init --link <路径>` 或 `byk alias@<名字>.link <路径>`。",
        ),
    },
    Concept {
        name: "file",
        description: Text::new("alias files and file methods", "别名文件与文件方法"),
        body: Text::new(
            "\
An alias file is a JSON object stored as <name>.byk.json; the anonymous file is
.byk.json.

Locations:
  - work domain: the current directory
  - alias domain: ~/.fcbyk/alias/

File names may contain letters, digits, `-`, `_`, and CJK characters only; they
cannot contain `.`, `@`, `/`, or spaces. An invalid name is skipped and reported
by `byk .check`.

Two ways to use a file:
  - run an alias inside it:  byk work@ops <alias...>
  - manage the file itself:  byk work@ops.<method> [args...]
    methods: init, destroy, clear, set, remove, json, path, rename, clone,
             merge, link, help   (byk work@ops.help lists them all)

Alias keys cannot contain `@` or `.`. Nested objects are groups addressed by
spaces (byk work@ops dev build). A group or alias marked `--private: true`
stays out of the merged space and is reachable only by file address.",
            "\
别名文件是 JSON 对象，文件名形如 <name>.byk.json，匿名文件是 .byk.json。

位置：
  - work 域：当前目录
  - alias 域：~/.fcbyk/alias/

文件名只能含字母、数字、`-`、`_` 与中日韩字符，不能含 `.`、`@`、`/` 或空格；
非法文件名会被跳过，并由 `byk .check` 报告。

两种用法：
  - 运行文件里的别名：byk work@ops <别名...>
  - 管理文件本身：  byk work@ops.<方法> [参数...]
    方法：init、destroy、clear、set、remove、json、path、rename、clone、
          merge、link、help（byk work@ops.help 列出全部）

文件里的 key 不能含 `@` 与 `.`；嵌套对象是分组，按空格寻址
（byk work@ops dev build）。标了 `--private: true` 的分组或别名不进入合并
空间，只能用文件地址调用。",
        ),
    },
    Concept {
        name: "alias",
        description: Text::new(
            "alias lookup, the merged space, and conflicts",
            "别名寻址、合并空间与冲突",
        ),
        body: Text::new(
            "\
An alias is a key in the root object of an alias file; a nested object is a
group.

Addressing:
  - byk <alias> [sub_alias]... [args...]: walk the merged space by spaces,
    longest prefix wins, stop at a leaf, the remaining words become arguments
  - byk <DOMAIN@NAME> <alias>...: walk one file only
  - landing on a group (or giving a file address alone) lists its children

The merged space:
  - work (current directory) and alias (~/.fcbyk/alias/); every file has equal
    standing
  - when the hash lock is enabled, work leaves the merged space and bare calls
    scan only alias
  - groups are unioned; a leaf defined by several files is a conflict — bare
    calls list the sources and refuse to run
  - pick one with a file address to run it

Leaf forms:
  - string: a shell command
  - array: a command array (mode 0 joins, 1 runs directly, 2 runs aliases in
    order, 3 runs aliases in order relative to the containing group)
  - object: --cmd, --cwd, --mode, --desc, --paths, --var, --private, ...

Placeholders: ${args} / ${...args} pass arguments through; ${file_dir},
${work_dir}, and others are described in the documentation.",
            "\
别名是别名文件根对象里的 key；嵌套对象是分组。

寻址：
  - byk <别名> [子别名]... [参数...]：在合并空间按空格逐词下钻，最长前缀匹配，
    遇叶子即停，剩下的词作为参数
  - byk <DOMAIN@NAME> <别名>...：只在这一个文件里下钻
  - 停在分组上（或只给文件地址）会列出子别名，不执行

合并空间：
  - 由 work（当前目录）与 alias（~/.fcbyk/alias/）组成，所有文件地位平等
  - 哈希锁开启后 work 退出合并空间，裸调用只查 alias
  - 同名分组取并集；同一个叶子被多个文件定义就是冲突——裸调用会列出所有来源
    并拒绝执行
  - 用文件地址指定其中一份即可运行

叶子写法：
  - 字符串：shell 命令
  - 数组：命令数组（模式 0 拼接、1 直接执行、2 顺序执行别名、3 相对分组顺序执行）
  - 对象：--cmd、--cwd、--mode、--desc、--paths、--var、--private 等

占位符：${args} / ${...args} 透传参数；${file_dir}、${work_dir} 等见文档。",
        ),
    },
];

/// 概念主题的 `(名字, 一句话说明)`，供 `.help` 索引与补全共用。
pub(crate) fn concepts() -> Vec<(&'static str, &'static str)> {
    CONCEPTS
        .iter()
        .map(|concept| (concept.name, concept.description.get()))
        .collect()
}

/// `.help` 的补全：主题名（命令 + 概念）；只收一个主题，已有主题后不再给候选。
pub(crate) fn complete(args: &[String], partial: &str) -> Vec<String> {
    if !args.is_empty() {
        return Vec::new();
    }
    let mut candidates: Vec<String> = super::all()
        .into_iter()
        .map(|(name, _)| name.to_string())
        .chain(concepts().into_iter().map(|(name, _)| name.to_string()))
        .filter(|name| name.starts_with(partial))
        .collect();
    candidates.sort();
    candidates.dedup();
    candidates
}

/// 主题的补全说明：命令取命令表，概念取概念表。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    super::describe_name(candidate).or_else(|| {
        CONCEPTS
            .iter()
            .find(|concept| concept.name == candidate)
            .map(|concept| concept.description.get())
    })
}

/// 一个已解析的主题。
enum Topic {
    Command(&'static str),
    Concept(&'static Concept),
}

/// `.help [TOPIC]`：无参数出索引，给主题时打印对应帮助。
pub(crate) fn run(args: &[String], layout: &PathLayout) -> CommandResult {
    match args {
        [] => index(),
        [only] if only == "-h" || only == "--help" => index(),
        [topic] => match resolve_topic(topic)? {
            Topic::Command(command) => command_help(command, layout),
            Topic::Concept(concept) => {
                println!();
                println!("{}", concept.body.get());
                println!();
                Ok(Outcome::Done)
            }
        },
        _ => Err(tr!("help takes at most one topic", "help 最多接收一个主题").to_string()),
    }
}

fn index() -> CommandResult {
    crate::output::page::render_help_index(&super::all(), &concepts());
    Ok(Outcome::Done)
}

/// 主题解析：精确匹配优先（命令可带前导 `.`），其次唯一前缀；不命中与歧义分别报错。
fn resolve_topic(raw: &str) -> Result<Topic, String> {
    let (name, commands_only) = match raw.strip_prefix('.') {
        Some(rest) => (rest, true),
        None => (raw, false),
    };
    if name.is_empty() {
        return Err(unknown_topic(raw));
    }

    if let Some(command) = super::parse_name(name) {
        return Ok(Topic::Command(command));
    }
    if !commands_only && let Some(concept) = CONCEPTS.iter().find(|concept| concept.name == name) {
        return Ok(Topic::Concept(concept));
    }

    let mut matches: Vec<Topic> = super::all()
        .into_iter()
        .map(|(command, _)| command)
        .filter(|command| command.starts_with(name))
        .map(Topic::Command)
        .collect();
    if !commands_only {
        matches.extend(
            CONCEPTS
                .iter()
                .filter(|concept| concept.name.starts_with(name))
                .map(Topic::Concept),
        );
    }

    match matches.len() {
        0 => Err(unknown_topic(raw)),
        1 => Ok(matches.remove(0)),
        _ => {
            let names: Vec<String> = matches
                .iter()
                .map(|topic| match topic {
                    Topic::Command(command) => format!(".{command}"),
                    Topic::Concept(concept) => concept.name.to_string(),
                })
                .collect();
            Err(trf!(
                "Ambiguous help topic: {} (matches: {})\nHint: write the full name",
                "帮助主题有歧义：{}（匹配：{}）\n提示：写出完整名称",
                raw,
                names.join(", ")
            ))
        }
    }
}

fn unknown_topic(raw: &str) -> String {
    trf!(
        "Unknown help topic: {} (run `byk .help` to list topics)",
        "未知帮助主题：{}（运行 `byk .help` 查看主题列表）",
        raw
    )
}

/// 命令主题：与 `byk .<command> -h` 同一份实现；curl 的 `-h` 会透传给 curl，
/// preview 的 `-h` 是预览参数，所以它们在这里单独给一页。
fn command_help(command: &'static str, layout: &PathLayout) -> CommandResult {
    if command == "preview" {
        println!();
        println!(
            "{}",
            tr!(
                "Preview what byk <args...> would run, without running it.",
                "预览 byk <参数...> 会执行什么，但不执行。"
            )
        );
        println!();
        for line in crate::output::table::usage_lines(
            tr!("byk .preview <args...>", "byk .preview <参数...>"),
            crate::utils::display::get_terminal_width() as usize,
        ) {
            println!("{line}");
        }
        println!();
        let arguments = [(
            "<args...>".to_string(),
            tr!(
                "Same words as byk <args...>; non-alias routes print the JSON string \"not an alias\"",
                "与 byk <参数...> 相同；非别名路由输出 JSON 字符串 \"not an alias\""
            ),
        )];
        print!(
            "{}",
            crate::output::table::section(tr!("Arguments:", "参数:"), &arguments)
        );
        println!();
        println!(
            "{}",
            tr!(
                "`.preview` has no options of its own: every word after it, including `-h`, goes to the same parser as `byk <args...>`.",
                "`.preview` 没有自己的选项：后面的所有词（包括 `-h`）都交给与 `byk <参数...>` 相同的解析器。"
            )
        );
        println!();
        return Ok(Outcome::Done);
    }
    if command == "curl" {
        println!();
        for line in crate::output::table::usage_lines(
            tr!("byk .curl [ARGS]...", "byk .curl [参数]..."),
            crate::utils::display::get_terminal_width() as usize,
        ) {
            println!("{line}");
        }
        println!();
        println!(
            "{}",
            tr!(
                "Run curl through byk's proxy settings. Every argument — including -h — is passed to curl unchanged.",
                "按 byk 的代理设置运行系统 curl。所有参数（包括 -h）都原样传给 curl。"
            )
        );
        println!();
        return Ok(Outcome::Done);
    }
    super::run(command, &["-h".to_string()], layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> PathLayout {
        let temp = tempfile::tempdir().unwrap();
        PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"))
    }

    #[test]
    fn concepts_do_not_shadow_builtin_commands() {
        for (name, _) in concepts() {
            assert_eq!(super::super::parse_name(name), None, "{name}");
        }
    }

    #[test]
    fn every_topic_resolves_exactly() {
        for (name, _) in super::super::all() {
            assert!(matches!(resolve_topic(name), Ok(Topic::Command(c)) if c == name));
            assert!(
                matches!(resolve_topic(&format!(".{name}")), Ok(Topic::Command(c)) if c == name)
            );
        }
        for (name, _) in concepts() {
            assert!(matches!(resolve_topic(name), Ok(Topic::Concept(c)) if c.name == name));
        }
    }

    #[test]
    fn unique_prefixes_resolve_across_commands_and_concepts() {
        assert!(matches!(resolve_topic("dom"), Ok(Topic::Concept(c)) if c.name == "domain"));
        assert!(matches!(resolve_topic("ali"), Ok(Topic::Concept(c)) if c.name == "alias"));
        assert!(matches!(resolve_topic("fil"), Ok(Topic::Concept(c)) if c.name == "file"));
        assert!(matches!(resolve_topic("pa"), Ok(Topic::Command(c)) if c == "paths"));
        assert!(matches!(resolve_topic("pr"), Ok(Topic::Command(c)) if c == "preview"));
    }

    #[test]
    fn ambiguous_prefix_lists_every_match() {
        let error = resolve_topic("co").err().unwrap();
        assert_eq!(
            error,
            "Ambiguous help topic: co (matches: .config, .completion)\nHint: write the full name"
        );
        let error = resolve_topic("h").err().unwrap();
        assert!(error.contains("matches: .hash, .help"), "{error}");
    }

    #[test]
    fn unknown_topic_points_at_the_index() {
        assert_eq!(
            resolve_topic("nope").err().unwrap(),
            "Unknown help topic: nope (run `byk .help` to list topics)"
        );
        // 带点的主题只按命令找
        assert!(resolve_topic(".domain").is_err());
        assert!(resolve_topic(".").is_err());
    }

    #[test]
    fn complete_offers_commands_and_concepts_once() {
        let all = complete(&[], "");
        for name in ["check", "help", "domain", "file", "alias"] {
            assert!(all.contains(&name.to_string()), "{name}");
        }
        assert_eq!(complete(&[], "dom"), vec!["domain".to_string()]);
        assert!(complete(&["domain".to_string()], "").is_empty());
    }

    #[test]
    fn describe_covers_commands_and_concepts() {
        assert_eq!(describe("check"), Some("check alias files for problems"));
        assert_eq!(
            describe("domain"),
            Some("domains: work and alias, and file addresses")
        );
        assert_eq!(describe("nope"), None);
    }

    #[test]
    fn more_than_one_topic_is_refused() {
        let Err(error) = run(&["check".to_string(), "file".to_string()], &layout()) else {
            panic!("two topics must be refused");
        };
        assert_eq!(error, "help takes at most one topic");
    }
}
