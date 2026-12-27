//! 当前 shell 的补全集成操作：状态、安装/卸载与脚本候选协议，供 `cli.completion.*` 使用。
//!
//! 只负责检测 shell、改启动文件与输出候选；参数校验与帮助在对象层。

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use colored::Colorize;

use super::detect::{self, Detected, Detection, Shell, Source};
use super::rc::{self, State};

use crate::i18n::{tr, trf};
use crate::model::PathLayout;
use crate::output::table;
use crate::utils::io::write_stdout;

/// 一屏说清：哪个 shell、改哪个文件、装没装，以及能做什么。
fn status_block() -> Result<String, String> {
    match target()? {
        Target::File { path, detected } => {
            let content = rc::read(&path)?;
            let state = content
                .as_deref()
                .map(rc::inspect)
                .unwrap_or(State::Missing);
            Ok(render_status(&path, detected, &state))
        }
        Target::NoFile(missing) => Ok(render_no_file(&missing)),
    }
}

/// 状态三行（无前导空行），供对象路由 `cli.completion.status` 复用。
pub(crate) fn status_text() -> Result<String, String> {
    Ok(status_block()?.trim_start_matches('\n').to_string())
}

/// 把当前 shell 的补全块写进启动文件；已有的旧块原地更新。
pub(crate) fn install_current() -> Result<(), String> {
    let (path, shell) = current_target()?;
    let current = rc::read(&path)?;
    let text = current.as_deref().unwrap_or_default();
    let state = rc::inspect(text);

    let Some(updated) = rc::ensure(text, shell.name()) else {
        eprintln!(
            "{}",
            trf!(
                "Completion is already installed in {} ({})",
                "补全已安装在 {}（{}）",
                path.display(),
                state.location().unwrap_or_default()
            )
        );
        return Ok(());
    };

    rc::write(&path, &updated)?;
    if current.is_none() {
        eprintln!("{}", trf!("Created {}", "已创建 {}", path.display()));
    }
    if state == State::Missing {
        eprintln!(
            "{}",
            trf!(
                "Installed {0} completion in {1}",
                "已在 {1} 中安装 {0} 补全",
                shell.name(),
                path.display()
            )
        );
    } else {
        eprintln!(
            "{}",
            trf!(
                "Updated {0} completion in {1}",
                "已更新 {1} 中的 {0} 补全",
                shell.name(),
                path.display()
            )
        );
    }
    // PowerShell 没有 `source`，点号才是它的求值动词
    let reload = match shell {
        Shell::Pwsh | Shell::PowerShell51 => format!("`. {}`", path.display()),
        _ => format!("`source {}`", path.display()),
    };
    eprintln!(
        "{}",
        trf!(
            "Run {} or restart your shell to pick it up",
            "运行 {} 或重启 shell 使其生效",
            reload
        )
    );
    Ok(())
}

/// 摘掉当前 shell 启动文件里的补全块，其余内容原样保留。
pub(crate) fn uninstall_current() -> Result<(), String> {
    let (path, shell) = current_target()?;
    let Some(current) = rc::read(&path)? else {
        report_not_installed(&path);
        return Ok(());
    };

    let Some(updated) = rc::remove(&current) else {
        report_not_installed(&path);
        return Ok(());
    };

    rc::write(&path, &updated)?;
    eprintln!(
        "{}",
        trf!(
            "Removed {0} completion from {1}",
            "已从 {1} 中移除 {0} 补全",
            shell.name(),
            path.display()
        )
    );
    Ok(())
}

fn report_not_installed(path: &Path) {
    eprintln!(
        "{}",
        trf!(
            "Completion is not installed in {}",
            "{} 中未安装补全",
            path.display()
        )
    );
}

/// 补全脚本内部协议：输出候选，一行一个。
///
/// 选项只解析到第一个载荷词或 `--` 为止；`--` 之后即使以 `-` 开头也是候选词。
pub(crate) fn candidates(args: &[String], layout: &PathLayout) -> Result<(), String> {
    let mut with_descriptions = false;
    let mut after_space = false;
    let mut delegate = false;
    let mut words = args;

    while let Some((flag, rest)) = words.split_first() {
        match flag.as_str() {
            "--with-descriptions" => with_descriptions = true,
            "--after-space" => after_space = true,
            "--delegate" => delegate = true,
            "-h" | "--help" => return write_stdout(candidates_help().as_bytes()),
            "--" => {
                words = rest;
                break;
            }
            _ => break,
        }
        words = rest;
    }

    let mut owned = words.to_vec();
    if after_space {
        // 末尾补空词 = 光标在空格后；5.1 传不了空参数，只能由调用方声明
        owned.push(String::new());
    }
    crate::completion::complete(&owned, layout, with_descriptions, delegate);
    Ok(())
}

fn candidates_help() -> String {
    let options = vec![
        (
            "--with-descriptions".to_string(),
            tr!(
                "Append a tab-separated hint after each candidate",
                "每个候选后附一段制表符分隔的说明"
            ),
        ),
        (
            "--after-space".to_string(),
            tr!(
                "Treat the cursor as sitting after a space",
                "把光标视为停在一个空格之后"
            ),
        ),
        (
            "--delegate".to_string(),
            tr!(
                "Hand a trailing-passthrough alias to the target command (zsh)",
                "把透传尾参的别名交给目标命令处理（zsh）"
            ),
        ),
        (
            "--help, -h".to_string(),
            tr!("Show this help", "显示此帮助"),
        ),
    ];

    let mut output = format!(
        "\n{}\n\n{} byk cli.completion.candidates [OPTIONS] -- <words...>\n\n",
        tr!(
            "Print completion candidates for the generated shell scripts.",
            "为生成的 shell 补全脚本输出候选。"
        ),
        tr!("Usage:", "用法:").green().bold()
    );
    output.push_str(&table::section(tr!("Options:", "选项:"), &options));
    output.push('\n');
    output
}

/// 这次要改的东西：一个启动文件，或者「没有文件」——后者是正常结果，不是错误。
enum Target {
    File { path: PathBuf, detected: Detected },
    NoFile(NoFile),
}

/// 为什么没有文件可改。
enum NoFile {
    /// 认出了 shell，但它不在补全生成器的覆盖范围里。
    Unsupported { name: String, source: Source },
    /// 连跑的是哪个 shell 都不知道（Windows 的 cmd、受限环境）。
    Unknown,
}

impl NoFile {
    /// 「没有文件」那一句。状态里不出现，`install` / `uninstall` 用它开头。
    fn headline(&self) -> String {
        match self {
            NoFile::Unsupported { name, source } => trf!(
                "No startup file for {} ({})",
                "找不到 {} 的启动文件（{}）",
                name,
                source.label()
            ),
            NoFile::Unknown => tr!(
                "No startup file: cannot tell which shell is running",
                "没有启动文件：无法判断当前运行的是哪个 shell"
            )
            .to_string(),
        }
    }

    /// 为什么没有、或者该怎么办。状态里单独一行，报错里是第二行。
    fn advice(&self) -> &'static str {
        match self {
            NoFile::Unsupported { .. } => tr!(
                "Only zsh, bash, fish and PowerShell have a startup file byk can edit",
                "只有 zsh、bash、fish 和 PowerShell 的启动文件可以被 byk 修改"
            ),
            NoFile::Unknown => tr!(
                "Only zsh, bash, fish and PowerShell are supported; run byk from one of them",
                "只支持 zsh、bash、fish 和 PowerShell；请在其中一个里运行 byk"
            ),
        }
    }

    /// 状态表里的 `shell` 行。
    fn shell_column(&self) -> String {
        match self {
            NoFile::Unsupported { name, source } => format!("{name} ({})", source.label()),
            NoFile::Unknown => tr!("unknown", "未知").to_string(),
        }
    }
}

/// 当前 shell 的启动文件；没有就说清楚为什么没有。
fn target() -> Result<Target, String> {
    match detect::detect() {
        Detection::Found(found) => {
            let home = dirs::home_dir().ok_or_else(|| {
                tr!("Cannot find your home directory", "找不到你的主目录").to_string()
            })?;
            let zdotdir = non_empty_var("ZDOTDIR").map(PathBuf::from);
            let xdg_config_home = non_empty_var("XDG_CONFIG_HOME").map(PathBuf::from);
            let path = found
                .shell
                .rc_path(&home, zdotdir.as_deref(), xdg_config_home.as_deref());

            Ok(Target::File {
                path,
                detected: found,
            })
        }
        Detection::Unsupported { name, source } => {
            Ok(Target::NoFile(NoFile::Unsupported { name, source }))
        }
        Detection::Unknown => Ok(Target::NoFile(NoFile::Unknown)),
    }
}

/// 要改文件时用的目标：没有启动文件就失败，并说明原因。
fn current_target() -> Result<(PathBuf, Shell), String> {
    match target()? {
        Target::File { path, detected } => Ok((path, detected.shell)),
        Target::NoFile(missing) => Err(format!("{}\n{}", missing.headline(), missing.advice())),
    }
}

/// 空字符串等同于没设：`ZDOTDIR=` 展开出来的路径不能是相对目录。
fn non_empty_var(name: &str) -> Option<OsString> {
    env::var_os(name).filter(|value| !value.is_empty())
}

fn render_status(path: &Path, detected: Detected, state: &State) -> String {
    let mut fields = vec![
        (
            tr!("Shell:", "Shell:"),
            format!("{} ({})", detected.shell.name(), detected.source.label()),
            Tone::Plain,
        ),
        (
            tr!("FilePath:", "文件路径:"),
            path.display().to_string(),
            Tone::Plain,
        ),
    ];

    // dotfiles 里 `.zshrc` 常是链接；改之前先让用户看见真正落到哪儿
    if let Some(target) = rc::link_target(path) {
        fields.push((
            tr!("Target:", "目标:"),
            target.display().to_string(),
            Tone::Plain,
        ));
    }

    let tone = if *state == State::Missing {
        Tone::Warn
    } else {
        Tone::Good
    };
    fields.push((tr!("Completion:", "补全:"), state.label(), tone));

    format!("\n{}", render_fields(&fields))
}

/// cmd / `sh` 之类：只有「没有文件」和为什么。
fn render_no_file(missing: &NoFile) -> String {
    let fields = [
        (tr!("Shell:", "Shell:"), missing.shell_column(), Tone::Plain),
        (
            tr!("FilePath:", "文件路径:"),
            tr!("(none)", "（无）").to_string(),
            Tone::Plain,
        ),
        (
            tr!("Completion:", "补全:"),
            tr!("not available", "不可用").to_string(),
            Tone::Warn,
        ),
    ];

    // 原因紧贴字段，不另起一段：它说的是 `Completion: not available` 这一行
    format!(
        "\n{}{}\n",
        render_fields(&fields),
        missing.advice().dimmed()
    )
}

#[derive(Clone, Copy)]
enum Tone {
    Plain,
    /// 已装、可用
    Good,
    /// 没装，或者压根用不了
    Warn,
}

/// 同一级的一组「标签: 值」。不把取值补齐到同一列——路径长短差得远，补出来的空白比信息还多。
fn render_fields(fields: &[(&'static str, String, Tone)]) -> String {
    let mut output = String::new();
    for (label, value, tone) in fields {
        let shown = match tone {
            Tone::Plain => value.clone(),
            Tone::Good => value.green().to_string(),
            Tone::Warn => value.yellow().to_string(),
        };
        output.push_str(&format!("{} {}\n", label.green().bold(), shown));
    }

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

    fn detected(shell: Shell, source: Source) -> Detected {
        Detected { shell, source }
    }

    #[test]
    fn status_puts_the_shell_the_file_and_the_state_on_one_level() {
        let text = strip_ansi(&render_status(
            Path::new("/home/coke/.zshrc"),
            detected(Shell::Zsh, Source::Parent),
            &State::Block {
                start: 12,
                end: 14,
                closed: true,
            },
        ));

        assert_eq!(
            text,
            "\nShell: zsh (from parent process)\n\
             FilePath: /home/coke/.zshrc\n\
             Completion: installed (lines 12-14)\n"
        );
    }

    #[test]
    fn status_puts_the_link_target_in_the_same_block() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("zshrc");
        std::fs::write(&real, "x\n").unwrap();
        let link = temp.path().join(".zshrc");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();

        #[cfg(unix)]
        {
            let text = strip_ansi(&render_status(
                &link,
                detected(Shell::Zsh, Source::Parent),
                &State::Missing,
            ));

            assert!(text.contains("FilePath: /"), "{text}");
            assert!(text.contains("Target: /"), "{text}");
            assert!(text.contains("Completion: not installed"), "{text}");
        }
    }

    #[test]
    fn status_without_a_file_names_the_shell_and_why() {
        let text = strip_ansi(&render_no_file(&NoFile::Unsupported {
            name: "sh".to_string(),
            source: Source::Environment,
        }));

        assert_eq!(
            text,
            "\nShell: sh (from $SHELL)\n\
             FilePath: (none)\n\
             Completion: not available\n\
             Only zsh, bash, fish and PowerShell have a startup file byk can edit\n"
        );
    }

    #[test]
    fn status_without_a_file_admits_an_unknown_shell() {
        let text = strip_ansi(&render_no_file(&NoFile::Unknown));

        assert!(text.contains("Shell: unknown"), "{text}");
        assert!(text.contains("FilePath: (none)"), "{text}");
        assert!(text.contains("run byk from one of them"), "{text}");
    }
}
