//! `help`：没给目标时列出别名文件地址与命令；给了目标与命令时显示用法与选项。
//!
//! 输出格式与 `byk -h` 对齐：Usage / Targets / Options / Commands。

use std::path::Path;

use colored::Colorize;
use serde_json::Value;

use crate::file::io::path::Target;
use crate::file::scope::Scope;
use crate::file::source::Forge;
use crate::file::spec::{OPTIONS, VERBS, Verb, VerbInfo, unknown_verb_message};
use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::output::help::help_options;
use crate::output::table;

pub(crate) fn run(
    target: &Target,
    args: &[String],
    _layout: &PathLayout,
) -> Result<String, String> {
    match args {
        [] => Ok(render_index(target)),
        [command] => render_command(target, command),
        _ => Err(tr!("help takes at most one command", "help 最多接收一个命令名").to_string()),
    }
}

/// 没给目标时的那一页：怎么寻址一个别名文件，别名文件的命令清单也在这里。
pub(crate) fn page() -> String {
    let commands: Vec<(String, String)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description.get().to_string()))
        .collect();

    let mut output = String::from("\n");
    output.push_str(tr!(
        "Manage an alias file: create it, edit what is in it, and inspect it.\n\n",
        "管理别名文件：创建、编辑其中的内容并查看它。\n\n"
    ));
    output.push_str(&trf!(
        "{} byk alias.file <TARGET> [OPTIONS] [COMMAND] [ARGS]...\n\n",
        "{} byk alias.file <目标> [选项] [命令] [参数]...\n\n",
        tr!("Usage:", "用法:").green().bold()
    ));
    output.push_str(&table::section(tr!("Targets:", "目标:"), &file_rows()));
    output.push('\n');
    output.push_str(&table::section(tr!("Options:", "选项:"), &help_options()));
    output.push('\n');
    output.push_str(&table::section(tr!("Commands:", "命令:"), &commands));
    output.push('\n');
    output
}

/// 可用的文件地址：当前目录（`work`）与全局别名目录（`alias`）。
fn file_rows() -> Vec<(String, String)> {
    Scope::ALL
        .iter()
        .map(|scope| {
            let description = match scope {
                Scope::Work => tr!(
                    "Alias files in the current directory",
                    "当前目录下的别名文件"
                ),
                Scope::Alias => tr!("Alias files under the CLI home", "CLI 主目录下的别名文件"),
            };
            (format!("{}@<name>", scope.name()), description.to_string())
        })
        .collect()
}

/// 帮助里的目标写法：`byk alias.file alias@ops`。
fn base(target: &Target) -> String {
    format!("byk alias.file {}", target.label())
}

/// `FilePath:` 的值：绝对路径，附带存在状态（未创建 / 断链 / 链接文件）。
fn target_line(target: &Target) -> String {
    let path = &target.path;
    let marker = match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            tr!(" (not created yet)", "（尚未创建）")
                .yellow()
                .to_string()
        }
        Ok(metadata) if metadata.file_type().is_symlink() && !path.exists() => {
            tr!(" (broken symlink)", "（断开的符号链接）")
                .yellow()
                .to_string()
        }
        Ok(_) if is_link_file(path) => tr!(" (link)", "（链接）").yellow().to_string(),
        _ => String::new(),
    };
    format!("{}{}", path.display(), marker)
}

fn is_link_file(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    matches!(serde_json::from_str::<Value>(&text), Ok(Value::String(_)))
}

fn render_index(target: &Target) -> String {
    let commands: Vec<(String, &'static str)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description.get()))
        .collect();
    let base = base(target);

    let mut output = String::from("\n");
    output.push_str(&trf!(
        "Commands for this alias file. Run `{} <command> -h` for details.\n\n",
        "这个别名文件的命令。运行 `{} <命令> -h` 查看详情。\n\n",
        base
    ));
    output.push_str(&trf!(
        "{} {}\n",
        "{} {}\n",
        tr!("FilePath:", "文件路径:").green().bold(),
        target_line(target)
    ));
    output.push_str(&trf!(
        "{} {} [OPTIONS] [COMMAND] [ARGS]...\n",
        "{} {} [选项] [命令] [参数]...\n",
        tr!("Usage:", "用法:").green().bold(),
        base
    ));
    output.push('\n');
    output.push_str(&table::section(tr!("Options:", "选项:"), &help_options()));
    output.push('\n');
    output.push_str(&table::section(tr!("Commands:", "命令:"), &commands));
    output.push('\n');
    output
}

fn render_command(target: &Target, name: &str) -> Result<String, String> {
    let Some(info) = VERBS.iter().find(|info| info.name == name) else {
        return Err(unknown_verb_message(name));
    };
    Ok(render_verb(&base(target), info, &target_line(target)))
}

fn render_verb(base: &str, info: &VerbInfo, target: &str) -> String {
    let options: Vec<(String, &'static str)> = OPTIONS
        .iter()
        .filter(|option| option.verb == info.verb)
        .map(|option| (option.syntax.to_string(), option.description.get()))
        .collect();

    let mut usage = format!(
        "{} {} {} {}",
        tr!("Usage:", "用法:").green().bold(),
        base,
        info.name,
        tr!("[OPTIONS]", "[选项]")
    );
    let tail = info.usage.get();
    if !tail.is_empty() {
        usage.push(' ');
        usage.push_str(tail);
    }

    let mut entries = help_options();
    entries.extend(options);

    let mut output = String::from("\n");
    output.push_str(info.description.get());
    output.push_str("\n\n");
    output.push_str(&trf!(
        "{} {}\n",
        "{} {}\n",
        tr!("FilePath:", "文件路径:").green().bold(),
        target
    ));
    output.push_str(&usage);
    output.push_str("\n\n");
    output.push_str(&table::section(tr!("Options:", "选项:"), &entries));
    if matches!(info.verb, Verb::Clone | Verb::Merge) {
        output.push('\n');
        output.push_str(&table::section(tr!("Sources:", "来源:"), &source_rows()));
        output.push_str(tr!(
            "  <spec> = <user>/<repo>[@<ref>][#<path>]; <ref> defaults to HEAD, a\n  directory <path> ends with `/`, and the `#` form lets the ref contain `/`.\n",
            "  <spec> = <user>/<repo>[@<ref>][#<path>]；<ref> 默认为 HEAD，\n  目录 <path> 以 `/` 结尾，`#` 写法允许 ref 含 `/`。\n"
        ));
    }
    output.push('\n');
    output
}

/// `clone` / `merge` 的来源形态：位置参数的全部写法。
///
/// 域名固定为 `work` / `alias`；平台前缀名取自 [`Forge::NAMES`]。
fn source_rows() -> Vec<(String, &'static str)> {
    let mut rows = vec![
        (
            Scope::ALL
                .iter()
                .map(|scope| format!("{}@name", scope.name()))
                .collect::<Vec<_>>()
                .join(", "),
            tr!(
                "An alias file in the current directory or the alias directory",
                "当前目录或全局别名目录里的别名文件"
            ),
        ),
        (
            "<path>".to_string(),
            tr!(
                "A local file; a bare name gets `.byk.json` appended",
                "本地文件；只写名字会自动补 `.byk.json`"
            ),
        ),
        (
            "<url>".to_string(),
            tr!(
                "An http(s) alias file, downloaded with curl",
                "http(s) 别名文件，用 curl 下载"
            ),
        ),
    ];
    rows.extend(Forge::NAMES.iter().map(|name| {
        let description = match *name {
            "github" => tr!(
                "A GitHub repository; the transport comes from `net.github`",
                "GitHub 仓库；传输通道由 `net.github` 决定"
            ),
            _ => tr!("A Gitee repository", "Gitee 仓库"),
        };
        (format!("{name}:<spec>"), description)
    }));
    rows.push((
        "tap:<user>/<repo>[@<ref>]/<key>".to_string(),
        tr!(
            "An entry from that repository's byk.tap.json",
            "该仓库 byk.tap.json 里的一个条目"
        ),
    ));
    rows
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::file::scope::Scope;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    fn layout() -> PathLayout {
        PathLayout::from_dirs(PathBuf::from("/root"), PathBuf::from("/root/alias"))
    }

    fn strip_ansi(s: &str) -> String {
        let mut result = String::new();
        let mut chars = s.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c == '\x1b' {
                chars.next();
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&inner) = chars.peek() {
                        chars.next();
                        if inner.is_alphabetic() {
                            break;
                        }
                    }
                }
            } else {
                result.push(c);
                chars.next();
            }
        }
        result
    }

    #[test]
    fn index_describes_the_addressed_file() {
        // 不用 `/root`：Linux runner 上 `/root` 存在但不可进入，`symlink_metadata` 拿到的是
        // PermissionDenied 而不是 NotFound，标记会变成空。
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        let text = strip_ansi(
            &run(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                &[],
                &layout,
            )
            .unwrap(),
        );

        assert!(text.starts_with(
            "\nCommands for this alias file. Run `byk alias.file alias@ops <command> -h` for details.\n\nFilePath: "
        ));
        assert!(text.contains(
            "ops.byk.json (not created yet)\nUsage: byk alias.file alias@ops [OPTIONS] [COMMAND] [ARGS]...\n\n"
        ));
        assert!(text.contains("Options:\n  --help, -h  Show this help\n"));
        assert!(text.contains("Commands:\n"));
        assert!(text.contains("  init     Create this alias file\n"));
        assert!(text.contains("  destroy  Delete this alias file\n"));
        assert!(text.contains("  clear    Reset this alias file to an empty object\n"));
        assert!(text.contains("  set      Create or update an alias\n"));
        assert!(text.contains("  remove   Remove an alias or group\n"));
        assert!(text.contains("  json     Show this alias file's JSON\n"));
        assert!(text.contains("  path     Print this alias file's absolute path\n"));
        assert!(text.contains("  rename   Rename this alias file\n"));
        assert!(text.contains("  clone    Copy a local or remote alias file into this file\n"));
        assert!(
            text.contains(
                "  merge    Merge another alias file's top-level aliases into this file\n"
            )
        );
        assert!(text.contains("  link     Point this file at another alias file\n"));
        assert!(!text.contains("  help "));
        assert!(text.ends_with("\n\n"));
    }

    #[test]
    fn target_line_marks_missing_plain_and_link_files() {
        let temp = tempfile::tempdir().unwrap();
        let layout = PathLayout::from_dirs(temp.path().to_path_buf(), temp.path().join("alias"));
        std::fs::create_dir_all(layout.alias_dir()).unwrap();

        let missing = strip_ansi(
            &run(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                &[],
                &layout,
            )
            .unwrap(),
        );
        assert!(missing.contains("ops.byk.json (not created yet)"));

        std::fs::write(layout.alias_dir().join("ops.byk.json"), "{}\n").unwrap();
        let plain = strip_ansi(
            &run(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                &[],
                &layout,
            )
            .unwrap(),
        );
        assert!(plain.contains("ops.byk.json\nUsage:"));

        std::fs::write(
            layout.alias_dir().join("ops.byk.json"),
            "\"/tmp/other.byk.json\"\n",
        )
        .unwrap();
        let link = strip_ansi(
            &run(
                &Target::for_scope(&layout, Scope::Alias, "ops"),
                &[],
                &layout,
            )
            .unwrap(),
        );
        assert!(link.contains("ops.byk.json (link)"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;

            std::fs::remove_file(layout.alias_dir().join("ops.byk.json")).unwrap();
            symlink(
                temp.path().join("missing.byk.json"),
                layout.alias_dir().join("ops.byk.json"),
            )
            .unwrap();
            let broken = strip_ansi(
                &run(
                    &Target::for_scope(&layout, Scope::Alias, "ops"),
                    &[],
                    &layout,
                )
                .unwrap(),
            );
            assert!(broken.contains("ops.byk.json (broken symlink)"), "{broken}");
        }
    }

    #[test]
    fn command_help_shows_usage_and_options() {
        let text = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["set"]),
                &layout(),
            )
            .unwrap(),
        );

        assert!(text.starts_with("\nCreate or update an alias\n\nFilePath: "));
        assert!(
            text.contains("\nUsage: byk alias.file alias@ops set [OPTIONS] [key]\n\nOptions:\n")
        );
        assert!(text.contains("  --help, -h"));
        assert!(text.contains("Show this help"));
        assert!(text.contains("  --cmd <command>"));
        assert!(text.contains("Set the alias command"));
        assert!(text.contains("  --paths <dir>"));
        assert!(text.contains("  --unset <fields>"));
        assert!(text.ends_with("\n\n"));
    }

    #[test]
    fn command_help_still_lists_help_option_without_other_options() {
        let text = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["path"]),
                &layout(),
            )
            .unwrap(),
        );

        assert!(text.starts_with("\nPrint this alias file's absolute path\n\nFilePath: "));
        assert!(text.contains("\nUsage: byk alias.file alias@ops path [OPTIONS]\n\nOptions:\n"));
        assert!(text.contains("  --help, -h  Show this help"));
    }

    #[test]
    fn command_help_includes_positional_placeholders() {
        let rename = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["rename"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(rename.contains("Usage: byk alias.file alias@ops rename [OPTIONS] <new-name>"));

        let link = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["link"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(link.contains("Usage: byk alias.file alias@ops link [OPTIONS] <target>"));

        let clone = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["clone"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(clone.contains("Usage: byk alias.file alias@ops clone [OPTIONS] <source>"));

        let init = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["init"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(init.contains("Usage: byk alias.file alias@ops init [OPTIONS]"));

        let remove = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["remove"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(remove.contains("Usage: byk alias.file alias@ops remove [OPTIONS] <key>"));
    }

    #[test]
    fn command_help_for_clone_lists_sources_instead_of_options() {
        let text = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["clone"]),
                &layout(),
            )
            .unwrap(),
        );

        assert!(text.contains("Usage: byk alias.file alias@ops clone [OPTIONS] <source>"));
        assert!(text.contains("\nSources:\n"));
        assert!(text.contains("work@name, alias@name"));
        assert!(text.contains("github:<spec>"));
        assert!(text.contains("the transport comes from `net.github`"));
        assert!(text.contains("gitee:<spec>"));
        // 通道不在来源语法里，帮助的 Sources 段不该再出现它们
        assert!(!text.contains("jsdelivr"));
        assert!(!text.contains("ghproxy"));
        // 已移除的选项不出现在帮助里；索引路由改为 `tap:` 前缀
        assert!(!text.contains("-gh"));
        assert!(!text.contains("--gitee"));
        assert!(text.contains("tap:<user>/<repo>"));
        assert!(!text.contains("--tap"));
        // 顺带装依赖的 `--deps` 已移除
        assert!(!text.contains("--deps"));
    }

    #[test]
    fn command_help_for_merge_lists_sources() {
        let text = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, "ops"),
                &args(&["merge"]),
                &layout(),
            )
            .unwrap(),
        );

        assert!(text.contains("Usage: byk alias.file alias@ops merge [OPTIONS] <source>"));
        assert!(text.contains("\nSources:\n"));
        assert!(text.contains("github:<spec>"));
        assert!(text.contains("tap:<user>/<repo>"));
    }

    #[test]
    fn local_and_anonymous_prefix() {
        let local = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Work, "ops"),
                &[],
                &layout(),
            )
            .unwrap(),
        );
        assert!(local.starts_with(
            "\nCommands for this alias file. Run `byk alias.file work@ops <command> -h` for details.\n\nFilePath: "
        ));
        assert!(local.contains("Usage: byk alias.file work@ops [OPTIONS]"));
        assert!(local.contains("  init     Create this alias file"));

        let anonymous = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, ""),
                &[],
                &layout(),
            )
            .unwrap(),
        );
        assert!(anonymous.contains("Usage: byk alias.file alias@ [OPTIONS]"));

        let local_set = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Work, "ops"),
                &args(&["set"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(local_set.contains("Usage: byk alias.file work@ops set [OPTIONS] [key]"));

        let anonymous_set = strip_ansi(
            &run(
                &Target::for_scope(&layout(), Scope::Alias, ""),
                &args(&["set"]),
                &layout(),
            )
            .unwrap(),
        );
        assert!(anonymous_set.contains("Usage: byk alias.file alias@ set [OPTIONS] [key]"));
    }

    #[test]
    fn rejects_unknown_command() {
        let err = run(
            &Target::for_scope(&layout(), Scope::Alias, "ops"),
            &args(&["bogus"]),
            &layout(),
        )
        .unwrap_err();

        assert!(err.starts_with("Unknown command: \"bogus\""));
        assert!(err.contains(
            "Available: init, destroy, clear, set, remove, json, path, rename, clone, merge, link"
        ));
        assert!(!err.contains(", help"));
    }

    #[test]
    fn rejects_extra_arguments() {
        let err = run(
            &Target::for_scope(&layout(), Scope::Alias, "ops"),
            &args(&["set", "extra"]),
            &layout(),
        )
        .unwrap_err();

        assert_eq!(err, "help takes at most one command");
    }
}
