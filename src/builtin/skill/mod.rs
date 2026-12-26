//! `byk -c skill`：把内嵌的 agent skill 写到磁盘，或原样打印。
//!
//! skill 正文编进二进制，与 CLI 同版本发布；`install` 只写一个文件
//! `<root>/byk-use/SKILL.md`，不碰别的东西。

use std::fs;
use std::path::{Path, PathBuf};

use colored::Colorize;

use crate::i18n::{Text, tr, trf};
use crate::model::PathLayout;
use crate::output::help::{
    VerbInfo, help_flag_candidates, help_options, requested_verb_help, verb_candidates,
};
use crate::output::table;
use crate::utils::io::write_stdout;
use crate::utils::path::{canonical, display_path, expand_home};

/// 内嵌的 skill 模板：仓库里那一份是唯一来源，版本与构建信息在输出时填入。
const SKILL_TEMPLATE: &str = include_str!("../../../skills/byk-use/SKILL.md");

/// 由 byk 生成的文件带这一行；删掉它就会被当成用户自己写的文件。
const MANAGED_PREFIX: &str = "<!-- managed by byk";

const SKILL_DIR: &str = "byk-use";
const SKILL_FILE: &str = "SKILL.md";

const BASE: &str = "byk -c skill";

const USAGE: Text = Text::new(
    "byk -c skill [OPTIONS] [COMMAND]",
    "byk -c skill [选项] [命令]",
);

/// 已注册的动词；顺序即帮助与补全顺序。
pub(crate) const VERBS: &[VerbInfo] = &[
    VerbInfo {
        name: "install",
        description: Text {
            en: "Install the byk-use skill into a directory",
            zh: "把 byk-use skill 装进指定目录",
        },
        usage: Text::new("<dir>", "<目录>"),
    },
    VerbInfo {
        name: "stdout",
        description: Text {
            en: "Print the embedded skill to stdout",
            zh: "把内嵌的 skill 打印到 stdout",
        },
        usage: Text::new("", ""),
    },
];

/// 补全说明：本命令的动词或 `--force`。
pub(crate) fn describe(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--force" => Some(tr!(
            "Overwrite a file byk did not generate",
            "覆盖不是 byk 生成的文件"
        )),
        _ => VERBS
            .iter()
            .find(|info| info.name == candidate)
            .map(|info| info.description.get()),
    }
}

/// 补全候选：动词，以及动词之后的开关。目标路径交给用户自己写。
pub(crate) fn complete(args: &[String], partial: &str, _layout: &PathLayout) -> Vec<String> {
    let Some(verb) = args.first().map(String::as_str) else {
        return if partial.starts_with('-') {
            help_flag_candidates(partial)
        } else {
            verb_candidates(VERBS, partial)
        };
    };

    if !partial.starts_with('-') {
        return Vec::new();
    }
    let flags: &[&str] = match verb {
        "install" => &["--force", "--help", "-h"],
        "stdout" => &["--help", "-h"],
        _ => return Vec::new(),
    };
    flags
        .iter()
        .filter(|flag| flag.starts_with(partial))
        .map(|flag| (*flag).to_string())
        .collect()
}

pub(crate) fn run(args: &[String], _layout: &PathLayout) -> Result<(), String> {
    if let Some(info) = requested_verb_help(VERBS, args) {
        return write_stdout(verb_help(info).as_bytes());
    }

    let Some((verb, rest)) = args.split_first() else {
        return write_stdout(help().as_bytes());
    };

    match verb.as_str() {
        "-h" | "--help" => write_stdout(help().as_bytes()),
        "install" => install(rest),
        "stdout" => {
            expect_no_args(rest, "stdout")?;
            write_stdout(skill_text().as_bytes())
        }
        other => Err(unknown_command(other)),
    }
}

/// force 提示的文案风格：旧 `-c skill` 用 `--force`，对象模式用位置布尔参数。
#[derive(Clone, Copy)]
pub(crate) enum ForceHint {
    Flag,
    Boolean,
}

/// 写一次 `<root>/byk-use/SKILL.md`；已存在时按 managed 标记决定是否覆盖。
fn install(args: &[String]) -> Result<(), String> {
    let (raw, force) = parse_install(args)?;
    install_into(&raw, force, ForceHint::Flag)
}

/// 把内嵌 skill 装进 `raw` 指定的目录；路径展开与所有校验都在这里，调用面只传参。
pub(crate) fn install_into(raw: &str, force: bool, hint: ForceHint) -> Result<(), String> {
    let root = resolve_root(raw)?;

    if root.exists() && !root.is_dir() {
        return Err(trf!(
            "Not a directory: {}",
            "不是目录：{}",
            display_path(&root)
        ));
    }
    // 目录里已经有 SKILL.md，说明它本身就是 skill 目录：再往里装只会多嵌一层。
    if root.join(SKILL_FILE).exists() {
        let parent = root.parent().unwrap_or(Path::new("."));
        return Err(trf!(
            "Refusing to install into {}: it already contains SKILL.md, so it is a skill directory itself\nHint: pass its parent instead: {}",
            "拒绝安装到 {}：里面已经有 SKILL.md，它本身就是一个 skill 目录\n提示：改传它的父目录：{}",
            display_path(&root),
            display_path(parent)
        ));
    }

    let dir = root.join(SKILL_DIR);
    let target = dir.join(SKILL_FILE);

    // 目录或文件是链接时，写进去会改到链接指向的地方；那是仓库还是宿主的文件，
    // 只有用户知道，所以默认拒绝。
    let linked = is_symlink(&dir) || is_symlink(&target);
    if linked && !force {
        return Err(match hint {
            ForceHint::Flag => trf!(
                "Refusing to write through a symlink: {}\nHint: pass --force to follow it",
                "拒绝透过符号链接写入：{}\n提示：加 --force 才会跟随",
                display_path(&target)
            ),
            ForceHint::Boolean => trf!(
                "Refusing to write through a symlink: {}\nHint: pass true for force to follow it",
                "拒绝透过符号链接写入：{}\n提示：force 传 true 才会跟随",
                display_path(&target)
            ),
        });
    }

    let existing = match fs::read(&target) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(trf!(
                "Cannot read {}: {}",
                "无法读取 {}：{}",
                display_path(&target),
                error
            ));
        }
    };

    let content = skill_text();
    if let Some(bytes) = &existing {
        if bytes == content.as_bytes() {
            eprintln!(
                "{}",
                trf!("Up to date: {}", "已是最新：{}", display_path(&target))
            );
            return Ok(());
        }
        if !force && !is_managed(bytes) {
            return Err(match hint {
                ForceHint::Flag => trf!(
                    "Refusing to overwrite {}: not generated by byk\nHint: pass --force to overwrite it, or remove the file",
                    "拒绝覆盖 {}：不是 byk 生成的文件\n提示：加 --force 覆盖，或先删掉它",
                    display_path(&target)
                ),
                ForceHint::Boolean => trf!(
                    "Refusing to overwrite {}: not generated by byk\nHint: pass true for force to overwrite it, or remove the file",
                    "拒绝覆盖 {}：不是 byk 生成的文件\n提示：force 传 true 覆盖，或先删掉它",
                    display_path(&target)
                ),
            });
        }
    }

    fs::create_dir_all(&dir).map_err(|error| {
        trf!(
            "Cannot create {}: {}",
            "无法创建 {}：{}",
            display_path(&dir),
            error
        )
    })?;
    fs::write(&target, &content).map_err(|error| {
        trf!(
            "Cannot write {}: {}",
            "无法写入 {}：{}",
            display_path(&target),
            error
        )
    })?;

    let shown = display_path(&target);
    if existing.is_some() {
        eprintln!("{}", trf!("Updated {}", "已更新 {}", shown));
    } else {
        eprintln!("{}", trf!("Created {}", "已创建 {}", shown));
    }
    if linked {
        eprintln!(
            "{}",
            trf!(
                "Wrote through symlink to {}",
                "已透过符号链接写入 {}",
                display_path(&canonical(&target))
            )
        );
    }
    Ok(())
}

/// `[--force] <root>`，开关与目标都不限顺序。
fn parse_install(args: &[String]) -> Result<(String, bool), String> {
    let mut root = None;
    let mut force = false;

    for arg in args {
        match arg.as_str() {
            "--force" => force = true,
            other if other.starts_with('-') => {
                return Err(trf!(
                    "Unknown option: {}\nHint: run `byk -c skill install -h`",
                    "未知选项：{}\n提示：运行 `byk -c skill install -h`",
                    other
                ));
            }
            other => {
                if root.replace(other.to_string()).is_some() {
                    return Err(trf!(
                        "`install` takes one target, got an extra: {}",
                        "`install` 只接受一个目标，多出：{}",
                        other
                    ));
                }
            }
        }
    }

    let Some(root) = root else {
        return Err(trf!(
            "Missing target\nUsage: byk -c skill install [OPTIONS] <dir>\nHint: pass a directory such as ~/.claude/skills",
            "缺少目标\n用法: byk -c skill install [选项] <目录>\n提示：传一个目录，如 ~/.claude/skills"
        ));
    };
    Ok((root, force))
}

/// `~` 展开、相对路径按当前目录变绝对，并去掉 `.` 之类的冗余段。
fn resolve_root(raw: &str) -> Result<PathBuf, String> {
    std::path::absolute(expand_home(raw)).map_err(|error| {
        trf!(
            "Cannot resolve the target path: {}",
            "无法解析目标路径：{}",
            error
        )
    })
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

fn is_managed(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).contains(MANAGED_PREFIX)
}

/// 输出用的正文：把模板里的版本与构建信息换成这次编译的值。
pub(crate) fn skill_text() -> String {
    SKILL_TEMPLATE
        .replace("{{version}}", env!("CARGO_PKG_VERSION"))
        .replace(
            "{{build}}",
            &provenance(env!("GIT_HASH"), env!("BUILD_DATE")),
        )
}

/// `26b0577f0 2026-12-16`；没有 git 的构建里哈希是 `unknown`，只留日期。
fn provenance(commit: &str, date: &str) -> String {
    if commit == "unknown" {
        date.to_string()
    } else {
        format!("{commit} {date}")
    }
}

fn expect_no_args(args: &[String], verb: &str) -> Result<(), String> {
    match args.first() {
        None => Ok(()),
        Some(extra) => Err(trf!(
            "skill {} takes no arguments, got {:?}",
            "skill {} 不接受参数，多出 {:?}",
            verb,
            extra
        )),
    }
}

fn unknown_command(command: &str) -> String {
    trf!(
        "Unknown skill command: {:?}\nHint: run `byk -c skill -h`",
        "未知 skill 命令：{:?}\n提示：运行 `byk -c skill -h`",
        command
    )
}

fn help() -> String {
    let commands: Vec<(String, &'static str)> = VERBS
        .iter()
        .map(|info| (info.name.to_string(), info.description.get()))
        .collect();

    let mut output = format!(
        "\n{}\n\n",
        trf!(
            "Skill: byk-use {} (embedded)",
            "Skill：byk-use {}（内嵌）",
            env!("CARGO_PKG_VERSION")
        )
    );
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        USAGE.get()
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &help_options()));
    output.push('\n');
    output.push_str(&table::section(tr!("Commands:", "命令:"), &commands));
    output.push('\n');
    output
}

/// 单个动词的帮助页；`install` 多一个 `--force`。
fn verb_help(info: &VerbInfo) -> String {
    let options = if info.name == "install" {
        let mut options = vec![(
            "--force".to_string(),
            tr!(
                "Overwrite a file byk did not generate",
                "覆盖不是 byk 生成的文件"
            ),
        )];
        options.extend(help_options());
        options
    } else {
        help_options()
    };

    let context = if info.name == "install" {
        trf!(
            "Writes <dir>/byk-use/SKILL.md; missing directories are created.\n\n",
            "写入 <目录>/byk-use/SKILL.md；缺失目录会自动创建。\n\n"
        )
    } else {
        String::new()
    };

    let mut output = format!("\n{}\n\n{}", info.description.get(), context);
    output.push_str(&format!(
        "{} {}\n\n",
        tr!("Usage:", "用法:").green().bold(),
        info.usage_line(BASE)
    ));
    output.push_str(&table::section(tr!("Options:", "选项:"), &options));
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(text: &str) -> String {
        let mut result = String::new();
        let mut chars = text.chars().peekable();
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

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn the_template_carries_the_build_placeholders() {
        assert!(SKILL_TEMPLATE.contains("{{version}}"));
        assert!(SKILL_TEMPLATE.contains("{{build}}"));
    }

    #[test]
    fn the_output_states_the_version_and_leaves_no_placeholders() {
        let text = skill_text();

        assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
        assert!(text.contains(MANAGED_PREFIX), "{text}");
        assert!(!text.contains("{{version}}"), "{text}");
        assert!(!text.contains("{{build}}"), "{text}");
    }

    #[test]
    fn provenance_omits_an_unknown_commit() {
        assert_eq!(provenance("unknown", "2026-12-16"), "2026-12-16");
        assert_eq!(
            provenance("26b0577f0", "2026-12-16"),
            "26b0577f0 2026-12-16"
        );
    }

    #[test]
    fn install_creates_missing_directories() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("nested").join("skills");

        install(&[root.to_string_lossy().into_owned()]).unwrap();

        let written = root.join("byk-use").join("SKILL.md");
        assert_eq!(fs::read_to_string(&written).unwrap(), skill_text());
    }

    #[test]
    fn install_reports_up_to_date_without_rewriting() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        install(&[root.to_string_lossy().into_owned()]).unwrap();

        let written = root.join("byk-use").join("SKILL.md");
        let before = fs::metadata(&written).unwrap().modified().unwrap();
        install(&[root.to_string_lossy().into_owned()]).unwrap();
        let after = fs::metadata(&written).unwrap().modified().unwrap();

        assert_eq!(before, after);
        assert_eq!(fs::read_to_string(&written).unwrap(), skill_text());
    }

    #[test]
    fn install_refuses_a_file_it_did_not_generate() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let dir = root.join("byk-use");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "mine\n").unwrap();

        let error = install(&[root.to_string_lossy().into_owned()]).unwrap_err();
        assert!(error.contains("not generated by byk"), "{error}");
        assert_eq!(fs::read_to_string(dir.join("SKILL.md")).unwrap(), "mine\n");
    }

    #[test]
    fn install_force_overwrites_a_foreign_file() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let dir = root.join("byk-use");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "mine\n").unwrap();

        install(&[root.to_string_lossy().into_owned(), "--force".into()]).unwrap();

        assert_eq!(
            fs::read_to_string(dir.join("SKILL.md")).unwrap(),
            skill_text()
        );
    }

    #[test]
    fn install_treats_a_marked_file_as_managed() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let dir = root.join("byk-use");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("{MANAGED_PREFIX} old -->\nstale body\n"),
        )
        .unwrap();

        install(&[root.to_string_lossy().into_owned()]).unwrap();

        assert_eq!(
            fs::read_to_string(dir.join("SKILL.md")).unwrap(),
            skill_text()
        );
    }

    #[test]
    fn install_rejects_a_directory_that_is_already_a_skill() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills").join("byk-use");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("SKILL.md"), "---\nname: byk-use\n---\n").unwrap();

        let error = install(&[root.to_string_lossy().into_owned()]).unwrap_err();

        assert!(error.contains("already contains SKILL.md"), "{error}");
        assert!(error.contains("pass its parent"), "{error}");
    }

    #[test]
    fn install_accepts_a_plain_directory_named_byk_use() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("byk-use");

        install(&[root.to_string_lossy().into_owned()]).unwrap();

        assert!(root.join("byk-use").join("SKILL.md").is_file());
    }

    #[test]
    fn install_rejects_a_root_that_is_a_file() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        fs::write(&root, "not a directory").unwrap();

        let error = install(&[root.to_string_lossy().into_owned()]).unwrap_err();
        assert!(error.contains("Not a directory"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn install_refuses_a_symlinked_skill_directory() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("skills");
        let real = temp.path().join("repo");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, root.join("byk-use")).unwrap();

        let error = install(&[root.to_string_lossy().into_owned()]).unwrap_err();
        assert!(
            error.contains("Refusing to write through a symlink"),
            "{error}"
        );

        install(&[root.to_string_lossy().into_owned(), "--force".into()]).unwrap();
        assert_eq!(
            fs::read_to_string(real.join("SKILL.md")).unwrap(),
            skill_text()
        );
    }

    #[test]
    fn install_requires_a_target() {
        assert!(install(&[]).unwrap_err().contains("Missing target"));
        assert!(
            install(&args(&["--force"]))
                .unwrap_err()
                .contains("Missing target")
        );
    }

    #[test]
    fn install_takes_one_target_only() {
        let error = install(&args(&["a", "b"])).unwrap_err();
        assert!(error.contains("takes one target"), "{error}");
    }

    #[test]
    fn install_rejects_unknown_options() {
        let error = install(&args(&["--bogus"])).unwrap_err();
        assert!(error.contains("Unknown option: --bogus"), "{error}");
    }

    #[test]
    fn a_relative_root_is_resolved_against_the_working_directory() {
        let resolved = resolve_root("skills").unwrap();
        assert!(resolved.is_absolute());
        assert!(resolved.ends_with("skills"));
    }

    #[test]
    fn stdout_rejects_arguments() {
        let layout = PathLayout::from_dirs(PathBuf::from("/tmp"), PathBuf::from("/tmp"));
        let error = run(&args(&["stdout", "extra"]), &layout).unwrap_err();
        assert!(error.contains("takes no arguments"), "{error}");
    }

    #[test]
    fn help_lists_both_verbs_and_the_version() {
        let text = strip_ansi(&help());

        assert!(text.starts_with("\nSkill: byk-use "), "{text}");
        assert!(text.contains("(embedded)"), "{text}");
        assert!(
            text.contains("Usage: byk -c skill [OPTIONS] [COMMAND]"),
            "{text}"
        );
        assert!(text.contains("  install  "), "{text}");
        assert!(text.contains("  stdout   "), "{text}");
    }

    #[test]
    fn install_help_lists_force() {
        let info = VERBS.iter().find(|info| info.name == "install").unwrap();
        let text = strip_ansi(&verb_help(info));

        assert!(
            text.contains("Usage: byk -c skill install [OPTIONS] <dir>"),
            "{text}"
        );
        assert!(text.contains("Writes <dir>/byk-use/SKILL.md"), "{text}");
        assert!(text.contains("--force"), "{text}");
    }

    #[test]
    fn complete_offers_verbs_and_install_flags() {
        let layout = PathLayout::from_dirs(PathBuf::from("/tmp"), PathBuf::from("/tmp"));

        assert_eq!(complete(&[], "", &layout), vec!["install", "stdout"]);
        assert_eq!(
            complete(&args(&["install"]), "-", &layout),
            vec!["--force", "--help", "-h"]
        );
        // 目标路径不补：目录候选没有先例，也不该凭空扫盘
        assert!(complete(&args(&["install"]), "~/", &layout).is_empty());
        assert!(complete(&args(&["bogus"]), "-", &layout).is_empty());
    }

    #[test]
    fn describe_explains_force_before_verbs() {
        assert_eq!(
            describe("install"),
            Some("Install the byk-use skill into a directory")
        );
        assert_eq!(
            describe("--force"),
            Some("Overwrite a file byk did not generate")
        );
        assert_eq!(describe("nope"), None);
    }
}
