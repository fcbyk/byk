//! 交互式占位符收集与确认。

use rustyline::DefaultEditor;
use std::collections::{HashMap, HashSet};
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::exit;

use super::SequenceStep;
use super::placeholder::{
    ExecValue, collect_exec_placeholders, collect_placeholders, expand_nested_exec,
    parse_alias_arguments_with_mapping, render_exec_argv, split_ternary,
};
use super::runner::{run_command, run_exec};
use crate::i18n::{tr, trf};
use crate::model::Command;
use crate::utils::quote::{join, quote};

/// 判断占位符是否为具名占位符 `{xxx}`（单层花括号，不含 ?）。
pub(super) fn is_named_placeholder(ph: &str) -> bool {
    if ph.len() < 3 {
        return false;
    }
    let bytes = ph.as_bytes();
    if bytes[0] != b'{' || bytes[ph.len() - 1] != b'}' {
        return false;
    }
    // 排除 {{xxx}}
    if bytes[1] == b'{' {
        return false;
    }
    let inner = &ph[1..ph.len() - 1];
    !inner.contains('?') && !inner.starts_with('$') && !inner.contains('{') && !inner.contains('}')
}

/// 判断占位符是否为可选透传 `{{xxx}}`（双层花括号）。
pub(super) fn is_optional_placeholder(ph: &str) -> bool {
    if ph.len() < 5 {
        return false;
    }
    if !ph.starts_with("{{") || !ph.ends_with("}}") {
        return false;
    }
    let inner = &ph[2..ph.len() - 2];
    !inner.contains('?') && !inner.contains('{') && !inner.contains('}')
}

/// 判断占位符是否为位置占位符 `${N}`（N 为数字，不含 args 和 ...args）。
pub(super) fn is_positional_placeholder(ph: &str) -> bool {
    if !ph.starts_with("${") || !ph.ends_with('}') {
        return false;
    }
    let inner = &ph[2..ph.len() - 1];
    if inner == "args" || inner.starts_with("...") {
        return false;
    }
    inner.parse::<usize>().is_ok()
}

/// 判断占位符是否为条件渲染占位符 `{xxx?...}`。
pub(super) fn is_conditional_placeholder(ph: &str) -> bool {
    if ph.len() < 4 {
        return false;
    }
    let bytes = ph.as_bytes();
    if bytes[0] != b'{' || bytes[ph.len() - 1] != b'}' {
        return false;
    }
    // 排除 {{xxx}}
    if bytes[1] == b'{' {
        return false;
    }
    let inner = &ph[1..ph.len() - 1];
    inner.contains('?')
}

/// 从 CLI 参数预填充占位符值。
///
/// 返回 (占位符→值的映射, 剩余未消费的 CLI 参数)。
pub(super) fn pre_fill_from_cli(
    positional: &[&String],
    conditional: &[&String],
    named: &[&String],
    cli_args: &[String],
) -> (HashMap<String, String>, Vec<String>) {
    let mut pre_filled: HashMap<String, String> = HashMap::new();
    let mut consumed: HashSet<usize> = HashSet::new();

    for ph in positional {
        let n = &ph[2..ph.len() - 1];
        if let Ok(idx) = n.parse::<usize>()
            && idx < cli_args.len()
            && !consumed.contains(&idx)
        {
            pre_filled.insert((*ph).clone(), cli_args[idx].clone());
            consumed.insert(idx);
        }
    }

    for ph in named {
        let key = if is_named_placeholder(ph) {
            &ph[1..ph.len() - 1]
        } else {
            &ph[2..ph.len() - 2]
        };
        for (i, arg) in cli_args.iter().enumerate() {
            if arg == key && !consumed.contains(&i) {
                consumed.insert(i);
                if i + 1 < cli_args.len() && !consumed.contains(&(i + 1)) {
                    pre_filled.insert((*ph).clone(), cli_args[i + 1].clone());
                    consumed.insert(i + 1);
                } else {
                    pre_filled.insert((*ph).clone(), String::new());
                }
                break;
            }
        }
    }

    for ph in conditional {
        let inner = &ph[1..ph.len() - 1];
        let (key, true_branch, _) = split_ternary(inner);
        for (i, arg) in cli_args.iter().enumerate() {
            if *arg == key && !consumed.contains(&i) {
                pre_filled.insert((*ph).clone(), true_branch);
                consumed.insert(i);
                break;
            }
        }
    }

    // 剩余未消费的 CLI 参数 → 用于 ${args} / ${...args}
    let remaining: Vec<String> = cli_args
        .iter()
        .enumerate()
        .filter(|(i, _)| !consumed.contains(i))
        .map(|(_, a)| a.clone())
        .collect();

    (pre_filled, remaining)
}

/// 显示带高亮占位符的命令模板。
pub(super) fn display_interactive_template(command: &str, placeholders: &[String]) {
    let raw = crate::utils::display::escape_for_display(command);
    println!("- {}", color_placeholders(&raw, placeholders));
}

/// 给模板里的占位符加黄色高亮；外围文本原样保留。
pub(super) fn color_placeholders(text: &str, placeholders: &[String]) -> String {
    let mut display = text.to_string();
    for ph in placeholders {
        let colored = format!("\x1b[33m{}\x1b[0m", ph);
        display = display.replace(ph.as_str(), &colored);
    }
    display
}

/// 读一行输入；读不到（无终端/EOF）按取消处理。
fn prompt_line(rl: &mut DefaultEditor, prompt: &str) -> String {
    match rl.readline(prompt) {
        Ok(line) => line.trim().to_string(),
        Err(_) => {
            println!("{}", tr!("\nCancelled", "\n已取消"));
            exit(0);
        }
    }
}

/// 单键 y/n 确认：按 y 立即执行，按 n 立即取消，其他键提示后继续等待。
fn confirm_execute() -> bool {
    let prompt = tr!("  Proceed? [y/n] ", "  是否执行？[y/n] ");
    let invalid = tr!(
        "  Invalid input. Please press 'y' to proceed, or 'n' to abort.",
        "  输入无效。请按 'y' 执行，或按 'n' 取消。"
    );
    let interactive = io::stdin().is_terminal();

    print!("{}", prompt);
    let _ = io::stdout().flush();
    let mut prompt_open = true;

    loop {
        let Some(ch) = read_key(interactive) else {
            if prompt_open && interactive {
                println!();
            }
            return false;
        };
        match ch {
            'y' | 'Y' => {
                if prompt_open {
                    if interactive {
                        println!("y");
                    } else {
                        println!();
                    }
                }
                return true;
            }
            'n' | 'N' => {
                if prompt_open {
                    if interactive {
                        println!("n");
                    } else {
                        println!();
                    }
                }
                return false;
            }
            '\x03' | '\x04' => {
                if prompt_open && interactive {
                    println!();
                }
                return false;
            }
            _ => {
                if prompt_open {
                    if interactive && !ch.is_control() {
                        println!("{}", ch);
                    } else {
                        println!();
                    }
                    prompt_open = false;
                }
                println!("{}", invalid);
            }
        }
    }
}

/// 顺序执行计划的一步：目标别名路径与将要执行的命令（模板，占位符已高亮）。
pub(super) struct SequencePlanEntry {
    pub path: String,
    pub command: Option<String>,
}

/// 顺序执行别名的计划展示：每步一行 `[key] 命令`，key 灰阶弱化，命令保持可读。
pub(super) fn format_sequence_plan(entries: &[SequencePlanEntry]) -> String {
    entries
        .iter()
        .map(|entry| match &entry.command {
            Some(command) => format!("\x1b[90m[{}]\x1b[0m {}", entry.path, command),
            None => format!("\x1b[90m[{}]\x1b[0m", entry.path),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 把预解析的目标命令渲染成计划条目；找不到命令的步骤只列路径。
pub(super) fn sequence_plan(paths: &[String], steps: &[SequenceStep]) -> Vec<SequencePlanEntry> {
    paths
        .iter()
        .map(|path| {
            let command = steps
                .iter()
                .find(|step| step.path == *path)
                .and_then(|step| step.command.as_ref())
                .and_then(plan_command);
            SequencePlanEntry {
                path: path.clone(),
                command,
            }
        })
        .collect()
}

/// 目标别名的命令预览：占位符保留模板并高亮，顺序别名嵌套时不出命令。
fn plan_command(command: &Command) -> Option<String> {
    match command {
        Command::Shell(text) => Some(color_placeholders(text, &collect_placeholders(text))),
        Command::Exec(argv) => {
            let placeholders = collect_exec_placeholders(argv);
            Some(color_placeholders(&join(argv), &placeholders))
        }
        Command::Sequence(_) => None,
    }
}

/// 交互模式最后的 `y/n` 确认；取消时打印提示并按不可信标记决定退出码。
pub(super) fn confirm_or_cancel(untrusted: bool) {
    if !confirm_execute() {
        println!("{}", tr!("\nCancelled", "\n已取消"));
        exit(if untrusted { 1 } else { 0 });
    }
}

/// 读取一个按键；终端下关闭行缓冲与回显，管道下从 stdin 读一个字节。
fn read_key(interactive: bool) -> Option<char> {
    if interactive {
        read_key_tty()
    } else {
        read_key_pipe()
    }
}

fn read_key_pipe() -> Option<char> {
    use std::io::Read;

    let mut buf = [0u8; 1];
    match io::stdin().lock().read(&mut buf) {
        Ok(1) => Some(buf[0] as char),
        _ => None,
    }
}

#[cfg(unix)]
fn read_key_tty() -> Option<char> {
    use std::os::fd::AsRawFd;

    let fd = io::stdin().as_raw_fd();
    let mut original: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut original) } != 0 {
        return read_key_pipe();
    }
    let mut raw = original;
    raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
    raw.c_cc[libc::VMIN] = 1;
    raw.c_cc[libc::VTIME] = 0;
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
        return read_key_pipe();
    }

    let mut buf = [0u8; 1];
    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), 1) };
    unsafe { libc::tcsetattr(fd, libc::TCSANOW, &original) };
    if n == 1 { Some(buf[0] as char) } else { None }
}

#[cfg(windows)]
fn read_key_tty() -> Option<char> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{
        ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, GetConsoleMode, GetStdHandle,
        ReadConsoleW, STD_INPUT_HANDLE, SetConsoleMode,
    };

    let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return read_key_pipe();
    }
    let mut original = 0u32;
    if unsafe { GetConsoleMode(handle, &mut original) } == 0 {
        return read_key_pipe();
    }
    let raw = original & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT);
    if unsafe { SetConsoleMode(handle, raw) } == 0 {
        return read_key_pipe();
    }

    let mut buf = [0u16; 1];
    let mut read = 0u32;
    let ok = unsafe {
        ReadConsoleW(
            handle,
            buf.as_mut_ptr().cast(),
            1,
            &mut read,
            std::ptr::null(),
        )
    };
    unsafe { SetConsoleMode(handle, original) };
    if ok != 0 && read == 1 {
        char::from_u32(buf[0] as u32)
    } else {
        None
    }
}

#[cfg(not(any(unix, windows)))]
fn read_key_tty() -> Option<char> {
    read_key_pipe()
}

/// 直接执行数组的交互确认：逐项提示占位符，确认解析后的 argv 后直接执行。
pub(super) fn execute_interactive_exec_impl(
    template: &[String],
    cli_args: &[String],
    working_dir: &Path,
    custom_paths: &[String],
    alias_stack: &str,
    untrusted: bool,
) -> ! {
    let mut rl = DefaultEditor::new().unwrap_or_else(|_| {
        eprintln!(
            "{}",
            tr!(
                "Error: interactive mode requires a terminal",
                "错误：交互模式需要终端"
            )
        );
        exit(1);
    });

    let placeholders = collect_exec_placeholders(template);
    let mut values: HashMap<String, ExecValue> = HashMap::new();

    if !placeholders.is_empty() {
        display_interactive_template(&join(template), &placeholders);

        let positional: Vec<&String> = placeholders
            .iter()
            .filter(|ph| is_positional_placeholder(ph))
            .collect();
        let conditional: Vec<&String> = placeholders
            .iter()
            .filter(|ph| is_conditional_placeholder(ph))
            .collect();
        let named: Vec<&String> = placeholders
            .iter()
            .filter(|ph| is_named_placeholder(ph) || is_optional_placeholder(ph))
            .collect();
        let has_rest_args = placeholders.iter().any(|ph| ph == "${...args}");
        let has_args = placeholders.iter().any(|ph| ph == "${args}");

        let (pre_filled, remaining_cli) =
            pre_fill_from_cli(&positional, &conditional, &named, cli_args);

        let mut positional_values: Vec<String> = Vec::new();
        let mut named_pairs: Vec<String> = Vec::new();
        let mut branch_placeholders: Vec<String> = Vec::new();

        // Step 1: ${N} 位置占位符
        for ph in &positional {
            if let Some(val) = pre_filled.get(ph.as_str()) {
                println!("  \x1b[33m{}\x1b[0m: {}", ph, val);
                values.insert((*ph).clone(), ExecValue::Scalar(val.clone()));
                if !val.is_empty() {
                    positional_values.push(val.clone());
                }
                continue;
            }
            let n = &ph[2..ph.len() - 1];
            let input = prompt_line(&mut rl, &format!("  ${{{}}}: ", n));
            if input.is_empty() {
                values.insert((*ph).clone(), ExecValue::Empty);
            } else {
                positional_values.push(input.clone());
                values.insert((*ph).clone(), ExecValue::Scalar(input));
            }
        }

        // Step 2: {xxx?...} 条件占位符
        for ph in &conditional {
            if let Some(val) = pre_filled.get(ph.as_str()) {
                println!("  \x1b[33m{}\x1b[0m: {}", ph, val);
                if val.is_empty() {
                    values.insert((*ph).clone(), ExecValue::Empty);
                } else {
                    values.insert((*ph).clone(), ExecValue::Scalar(val.clone()));
                    branch_placeholders.push((*ph).clone());
                }
                continue;
            }
            let inner = &ph[1..ph.len() - 1];
            let (_key, true_branch, false_branch) = split_ternary(inner);
            let false_label = if false_branch.is_empty() {
                tr!("skip", "跳过")
            } else {
                &false_branch
            };
            let input = prompt_line(
                &mut rl,
                &trf!(
                    "  [{}/{}] (y/N): ",
                    "  [{}/{}] (y/N)：",
                    true_branch,
                    false_label
                ),
            );
            let chosen = if input.to_lowercase().starts_with('y') {
                true_branch
            } else {
                false_branch
            };
            if chosen.is_empty() {
                values.insert((*ph).clone(), ExecValue::Empty);
            } else {
                values.insert((*ph).clone(), ExecValue::Scalar(chosen.clone()));
                branch_placeholders.push((*ph).clone());
            }
        }

        // Step 3: {xxx} 和 {{xxx}} 具名占位符
        for ph in &named {
            let optional = is_optional_placeholder(ph);
            let key = if optional {
                &ph[2..ph.len() - 2]
            } else {
                &ph[1..ph.len() - 1]
            };
            let value = if let Some(val) = pre_filled.get(ph.as_str()) {
                if val.is_empty() {
                    None
                } else {
                    println!("  \x1b[33m{}\x1b[0m: {}", ph, val);
                    named_pairs.push(key.to_string());
                    named_pairs.push(val.clone());
                    Some(val.clone())
                }
            } else {
                let input = prompt_line(&mut rl, &format!("  {}: ", key));
                if input.is_empty() {
                    None
                } else {
                    named_pairs.push(key.to_string());
                    named_pairs.push(input.clone());
                    Some(input)
                }
            };
            let value = match value {
                Some(text) if optional => ExecValue::Array(vec![key.to_string(), text]),
                Some(text) => ExecValue::Scalar(text),
                None if optional => ExecValue::Array(Vec::new()),
                None => ExecValue::Empty,
            };
            values.insert((*ph).clone(), value);
        }

        // Step 4: ${...args} / ${args} 参数
        let mut rest_values: Vec<String> = remaining_cli
            .iter()
            .filter(|arg| !arg.is_empty())
            .cloned()
            .collect();
        if has_rest_args || has_args {
            let hint = if rest_values.is_empty() {
                String::new()
            } else {
                format!("{} ", rest_values.join(" "))
            };
            let prompt = if has_rest_args {
                trf!("  ...args: {}", "  ...args：{}", hint)
            } else {
                trf!("  args: {}", "  args：{}", hint)
            };
            let input = prompt_line(&mut rl, &prompt);
            for arg in input.split_whitespace() {
                rest_values.push(arg.to_string());
            }
            if has_rest_args {
                values.insert(
                    "${...args}".to_string(),
                    ExecValue::Array(rest_values.clone()),
                );
            }
        }

        if has_args {
            let mut effective_args = positional_values;
            effective_args.extend(named_pairs);
            effective_args.extend(rest_values.iter().cloned());
            if placeholders.iter().any(|ph| ph != "${args}") {
                let args_str = if effective_args.is_empty() {
                    tr!("none", "无").to_string()
                } else {
                    effective_args.join(" ")
                };
                println!("  \x1b[33margs\x1b[0m: {}", args_str);
            }
            values.insert("${args}".to_string(), ExecValue::Array(effective_args));
        }

        // 三元分支里的嵌套占位符展开
        for ph in &branch_placeholders {
            let text = match values.get(ph) {
                Some(ExecValue::Scalar(text)) => text.clone(),
                _ => continue,
            };
            let expanded = expand_nested_exec(&text, &values);
            values.insert(ph.clone(), ExecValue::Scalar(expanded));
        }
    }

    let argv = render_exec_argv(template, &values);
    println!("- \x1b[1;32m{}\x1b[0m", join(&argv));
    confirm_or_cancel(untrusted);
    println!();

    run_exec(&argv, working_dir, custom_paths, alias_stack);
}

pub(super) fn execute_interactive_impl(
    command: &str,
    cli_args: &[String],
    placeholders: &[String],
    working_dir: &Path,
    custom_paths: &[String],
    alias_stack: &str,
    untrusted: bool,
) -> ! {
    // 零占位符：模板不接受参数，多写的直接丢弃
    let no_placeholders = placeholders.is_empty();
    let has_args = placeholders.iter().any(|ph| ph == "${args}");
    let show_args_info = has_args && placeholders.iter().any(|ph| ph != "${args}");

    let mut rl = DefaultEditor::new().unwrap_or_else(|_| {
        eprintln!(
            "{}",
            tr!(
                "Error: interactive mode requires a terminal",
                "错误：交互模式需要终端"
            )
        );
        exit(1);
    });

    if !placeholders.is_empty() {
        display_interactive_template(command, placeholders);
    }

    if no_placeholders {
        let (final_command, _) = parse_alias_arguments_with_mapping(command, cli_args, &[]);
        println!("- \x1b[1;32m{}\x1b[0m", final_command);

        confirm_or_cancel(untrusted);
        println!();

        run_command(&final_command, working_dir, custom_paths, alias_stack);
    }

    let positional: Vec<&String> = placeholders
        .iter()
        .filter(|ph| is_positional_placeholder(ph))
        .collect();
    let conditional: Vec<&String> = placeholders
        .iter()
        .filter(|ph| is_conditional_placeholder(ph))
        .collect();
    let named: Vec<&String> = placeholders
        .iter()
        .filter(|ph| is_named_placeholder(ph) || is_optional_placeholder(ph))
        .collect();
    let has_rest_args = placeholders.iter().any(|ph| ph == "${...args}");

    let (pre_filled, remaining_cli) =
        pre_fill_from_cli(&positional, &conditional, &named, cli_args);

    let mut cmd = command.to_string();
    let mut interactive_args: Vec<String> = Vec::new();
    let mut resolved_map: HashMap<String, String> = HashMap::new();

    // Step 1: ${N} 位置占位符
    for ph in &positional {
        if let Some(val) = pre_filled.get(ph.as_str()) {
            resolved_map.insert((*ph).clone(), val.clone());
            cmd = cmd.replace(ph.as_str(), val);
            println!("  \x1b[33m{}\x1b[0m: {}", ph, val);
            continue;
        }
        let n = &ph[2..ph.len() - 1];
        let input = match rl.readline(&format!("  ${{{}}}: ", n)) {
            Ok(line) => line.trim().to_string(),
            Err(_) => {
                println!("{}", tr!("\nCancelled", "\n已取消"));
                exit(0);
            }
        };
        if !input.is_empty() {
            resolved_map.insert((*ph).clone(), input.clone());
            cmd = cmd.replace(ph.as_str(), &quote(&input));
        } else {
            resolved_map.insert((*ph).clone(), String::new());
            cmd = cmd.replace(ph.as_str(), "");
        }
    }

    // Step 2: {xxx?...} 条件占位符
    for ph in &conditional {
        if let Some(val) = pre_filled.get(ph.as_str()) {
            resolved_map.insert((*ph).clone(), val.clone());
            cmd = cmd.replace(ph.as_str(), val);
            println!("  \x1b[33m{}\x1b[0m: {}", ph, val);
            continue;
        }
        let inner = &ph[1..ph.len() - 1];
        let (_key, true_branch, false_branch) = split_ternary(inner);
        let false_label = if false_branch.is_empty() {
            tr!("skip", "跳过")
        } else {
            &false_branch
        };

        let input = match rl.readline(&trf!(
            "  [{}/{}] (y/N): ",
            "  [{}/{}] (y/N)：",
            true_branch,
            false_label
        )) {
            Ok(line) => line,
            Err(_) => {
                println!("{}", tr!("\nCancelled", "\n已取消"));
                exit(0);
            }
        };
        let chosen = if input.trim().to_lowercase().starts_with('y') {
            true_branch.clone()
        } else {
            false_branch.clone()
        };
        resolved_map.insert((*ph).clone(), chosen.clone());
        cmd = cmd.replace(ph.as_str(), &chosen);
    }

    // Step 3: {xxx} 和 {{xxx}} 具名占位符
    for ph in &named {
        let key = if is_named_placeholder(ph) {
            &ph[1..ph.len() - 1]
        } else {
            &ph[2..ph.len() - 2]
        };

        if let Some(val) = pre_filled.get(ph.as_str()) {
            if !val.is_empty() {
                interactive_args.push(key.to_string());
                interactive_args.push(val.clone());
                println!("  \x1b[33m{}\x1b[0m: {}", ph, val);
                let resolved_val = if is_named_placeholder(ph) {
                    val.clone()
                } else {
                    format!("{} {}", key, val)
                };
                resolved_map.insert((*ph).clone(), resolved_val);
            }
            continue;
        }

        let input = match rl.readline(&format!("  {}: ", key)) {
            Ok(line) => line.trim().to_string(),
            Err(_) => {
                println!("{}", tr!("\nCancelled", "\n已取消"));
                exit(0);
            }
        };
        if !input.is_empty() {
            interactive_args.push(key.to_string());
            interactive_args.push(input.clone());
            let resolved_val = if is_named_placeholder(ph) {
                input.clone()
            } else {
                format!("{} {}", key, input)
            };
            resolved_map.insert((*ph).clone(), resolved_val);
        }
    }

    // Step 4: ${...args} / ${args} 参数提示
    if has_rest_args || has_args {
        for arg in &remaining_cli {
            if !arg.is_empty() {
                interactive_args.push(arg.clone());
            }
        }

        let cli_str: Vec<String> = remaining_cli
            .iter()
            .filter(|a| !a.is_empty())
            .cloned()
            .collect();
        let hint = if !cli_str.is_empty() {
            format!("{} ", cli_str.join(" "))
        } else {
            String::new()
        };
        let prompt = if has_rest_args {
            trf!("  ...args: {}", "  ...args：{}", hint)
        } else {
            trf!("  args: {}", "  args：{}", hint)
        };
        let input = match rl.readline(&prompt) {
            Ok(line) => line,
            Err(_) => {
                println!("{}", tr!("\nCancelled", "\n已取消"));
                exit(0);
            }
        };
        for arg in input.split_whitespace() {
            if !arg.is_empty() {
                interactive_args.push(arg.to_string());
            }
        }
    } else {
        // 无 ${...args} / ${args}，注入 CLI 剩余参数
        for arg in &remaining_cli {
            if !arg.is_empty() {
                interactive_args.push(arg.clone());
            }
        }
    }

    // 构建完整参数列表，用于 ${args} 解析
    let mut all_args: Vec<String> = Vec::new();
    let mut pre_consumed: Vec<usize> = Vec::new();
    for (i, ph) in positional.iter().enumerate() {
        if let Some(val) = resolved_map.get(ph.as_str())
            && !val.is_empty()
        {
            pre_consumed.push(i);
            all_args.push(val.clone());
        }
    }
    all_args.extend(interactive_args.clone());

    if show_args_info {
        let args_str = if all_args.is_empty() {
            tr!("none", "无").to_string()
        } else {
            all_args.join(" ")
        };
        println!("  \x1b[33margs\x1b[0m: {}", args_str);
    }

    let remaining_placeholders = collect_placeholders(&cmd);
    let final_command = if remaining_placeholders.is_empty() {
        cmd.clone()
    } else {
        parse_alias_arguments_with_mapping(&cmd, &all_args, &pre_consumed).0
    };

    println!("- \x1b[1;32m{}\x1b[0m", final_command);
    confirm_or_cancel(untrusted);
    println!();

    run_command(&final_command, working_dir, custom_paths, alias_stack);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_plan_lists_each_target() {
        let plan = format_sequence_plan(&[
            SequencePlanEntry {
                path: "git.查看本地标签".to_string(),
                command: Some("git tag -l".to_string()),
            },
            SequencePlanEntry {
                path: "dev.fmt-check".to_string(),
                command: Some("cargo fmt --check".to_string()),
            },
        ]);
        assert_eq!(
            plan,
            "\x1b[90m[git.查看本地标签]\x1b[0m git tag -l\n\x1b[90m[dev.fmt-check]\x1b[0m cargo fmt --check"
        );
    }

    #[test]
    fn sequence_plan_skips_missing_command_line() {
        let plan = format_sequence_plan(&[SequencePlanEntry {
            path: "dev.lint".to_string(),
            command: None,
        }]);
        assert_eq!(plan, "\x1b[90m[dev.lint]\x1b[0m");
    }

    #[test]
    fn named_placeholder_valid() {
        assert!(is_named_placeholder("{name}"));
        assert!(is_named_placeholder("{arg}"));
    }

    #[test]
    fn named_placeholder_too_short() {
        assert!(!is_named_placeholder("{}"));
        assert!(!is_named_placeholder("{a"));
        assert!(!is_named_placeholder("a}"));
    }

    #[test]
    fn named_placeholder_rejects_double_curly() {
        assert!(!is_named_placeholder("{{name}}"));
    }

    #[test]
    fn named_placeholder_rejects_dollar() {
        assert!(!is_named_placeholder("${args}"));
    }

    #[test]
    fn named_placeholder_rejects_ternary() {
        assert!(!is_named_placeholder("{debug?yes:no}"));
    }

    #[test]
    fn named_placeholder_rejects_nested() {
        assert!(!is_named_placeholder("{a{b}}"));
    }

    #[test]
    fn optional_placeholder_valid() {
        assert!(is_optional_placeholder("{{name}}"));
        assert!(is_optional_placeholder("{{flag}}"));
    }

    #[test]
    fn optional_placeholder_too_short() {
        // {{}} 只有 4 个字符，不满足 >=5 的要求
        assert!(!is_optional_placeholder("{{}}"));
        assert!(!is_optional_placeholder("{x}"));
    }

    #[test]
    fn optional_placeholder_rejects_ternary() {
        assert!(!is_optional_placeholder("{{debug?yes:no}}"));
    }

    #[test]
    fn positional_placeholder_valid() {
        assert!(is_positional_placeholder("${0}"));
        assert!(is_positional_placeholder("${1}"));
        assert!(is_positional_placeholder("${99}"));
    }

    #[test]
    fn positional_placeholder_rejects_args() {
        assert!(!is_positional_placeholder("${args}"));
    }

    #[test]
    fn positional_placeholder_rejects_rest_args() {
        assert!(!is_positional_placeholder("${...args}"));
    }

    #[test]
    fn positional_placeholder_rejects_non_numeric() {
        assert!(!is_positional_placeholder("${name}"));
    }

    #[test]
    fn conditional_placeholder_valid() {
        assert!(is_conditional_placeholder("{debug?--verbose:}"));
        assert!(is_conditional_placeholder("{flag?yes:no}"));
    }

    #[test]
    fn conditional_placeholder_too_short() {
        // {?} 只有 3 个字符，不满足 >=4 的要求
        assert!(!is_conditional_placeholder("{?}"));
        // {a} 不含 ?，不是条件占位符
        assert!(!is_conditional_placeholder("{a}"));
    }

    #[test]
    fn conditional_placeholder_rejects_double_curly() {
        assert!(!is_conditional_placeholder("{{debug?yes:no}}"));
    }

    #[test]
    fn conditional_placeholder_rejects_no_question() {
        assert!(!is_conditional_placeholder("{name}"));
    }

    #[test]
    fn pre_fill_empty_all() {
        let args: Vec<String> = vec![];
        let positional: Vec<&String> = vec![];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert!(filled.is_empty());
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_empty_cli_args() {
        let args: Vec<String> = vec![];
        let p0 = "${0}".to_string();
        let positional = vec![&p0];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // ${0} 索引 0 超出 args 范围，不会填充
        assert!(!filled.contains_key("${0}"));
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_positional_single() {
        let args = vec!["hello".to_string()];
        let p0 = "${0}".to_string();
        let positional = vec![&p0];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert_eq!(filled.get("${0}").unwrap(), "hello");
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_positional_out_of_range_skipped() {
        let args = vec!["a".to_string()];
        let p0 = "${0}".to_string();
        let p5 = "${5}".to_string();
        let positional = vec![&p0, &p5];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // ${0} 匹配，${5} 超出范围被跳过
        assert_eq!(filled.get("${0}").unwrap(), "a");
        assert!(!filled.contains_key("${5}"));
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_positional_multiple() {
        let args = vec!["first".to_string(), "second".to_string()];
        let p0 = "${0}".to_string();
        let p1 = "${1}".to_string();
        let positional = vec![&p0, &p1];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert_eq!(filled.get("${0}").unwrap(), "first");
        assert_eq!(filled.get("${1}").unwrap(), "second");
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_positional_no_duplicate_consumption() {
        // 同一个索引出现两次位置占位符时，后出现的不会重复消费
        let args = vec!["a".to_string()];
        let p0a = "${0}".to_string();
        let p0b = "${0}".to_string(); // 另一个 ${0}
        let positional = vec![&p0a, &p0b];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // 第一个 ${0} 消费了索引 0，第二个 ${0} 被 consumed 挡住了
        assert_eq!(filled.get("${0}").unwrap(), "a");
        assert_eq!(filled.len(), 1);
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_named_simple() {
        let args = vec!["name".to_string(), "Alice".to_string()];
        let named_str = "{name}".to_string();
        let named = vec![&named_str];
        let positional: Vec<&String> = vec![];
        let conditional: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert_eq!(filled.get("{name}").unwrap(), "Alice");
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_named_no_value_after_key() {
        // 具名占位符匹配到 key，但 key 是最后一个参数，没有 value
        let args = vec!["name".to_string()];
        let named_str = "{name}".to_string();
        let named = vec![&named_str];
        let positional: Vec<&String> = vec![];
        let conditional: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert_eq!(filled.get("{name}").unwrap(), "");
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_named_key_not_found() {
        let args = vec!["other".to_string(), "value".to_string()];
        let named_str = "{name}".to_string();
        let named = vec![&named_str];
        let positional: Vec<&String> = vec![];
        let conditional: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert!(filled.is_empty());
        assert_eq!(remaining, vec!["other", "value"]);
    }

    #[test]
    fn pre_fill_named_optional_placeholder() {
        let args = vec!["flag".to_string(), "on".to_string()];
        let named_str = "{{flag}}".to_string();
        let named = vec![&named_str];
        let positional: Vec<&String> = vec![];
        let conditional: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert_eq!(filled.get("{{flag}}").unwrap(), "on");
        assert!(remaining.is_empty());
    }

    #[test]
    fn pre_fill_named_skips_already_consumed() {
        // 位置占位符先消费了索引 0，具名占位符不应重复消费
        let args = vec!["a".to_string(), "b".to_string()];
        let p0 = "${0}".to_string();
        let named_str = "{a}".to_string(); // key 恰好是 "a"，和已消费的相同
        let positional = vec![&p0];
        let named = vec![&named_str];
        let conditional: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // ${0} 消费了 "a"
        assert_eq!(filled.get("${0}").unwrap(), "a");
        // {a} 试图匹配 key "a"，但索引 0 已消费，所以找下一个，索引 1="b" 不匹配
        assert!(!filled.contains_key("{a}"));
        assert_eq!(remaining, vec!["b"]);
    }

    #[test]
    fn pre_fill_conditional_matched() {
        let args = vec!["debug".to_string(), "extra".to_string()];
        let cond_str = "{debug?--verbose:}".to_string();
        let conditional = vec![&cond_str];
        let positional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // debug 匹配，true_branch = "--verbose"
        assert_eq!(filled.get("{debug?--verbose:}").unwrap(), "--verbose");
        assert_eq!(remaining, vec!["extra"]);
    }

    #[test]
    fn pre_fill_conditional_not_matched() {
        let args = vec!["release".to_string()];
        let cond_str = "{debug?--verbose:}".to_string();
        let conditional = vec![&cond_str];
        let positional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // debug 不匹配
        assert!(!filled.contains_key("{debug?--verbose:}"));
        assert_eq!(remaining, vec!["release"]);
    }

    #[test]
    fn pre_fill_conditional_key_already_consumed_by_positional() {
        let args = vec!["debug".to_string(), "extra".to_string()];
        let p0 = "${0}".to_string();
        let cond_str = "{debug?--verbose:}".to_string();
        let positional = vec![&p0];
        let conditional = vec![&cond_str];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        // ${0} 消费了 "debug"，条件占位符的 key 匹配但索引 0 已消费
        assert_eq!(filled.get("${0}").unwrap(), "debug");
        assert!(!filled.contains_key("{debug?--verbose:}"));
        assert_eq!(remaining, vec!["extra"]);
    }

    #[test]
    fn pre_fill_mixed_all_types() {
        let args = vec![
            "first".to_string(),    // idx 0 → ${0}
            "name".to_string(),     // idx 1 → key "name"
            "Alice".to_string(),    // idx 2 → value for {name}
            "debug".to_string(),    // idx 3 → key "debug"
            "leftover".to_string(), // idx 4 → remaining
        ];
        let p0 = "${0}".to_string();
        let named_str = "{name}".to_string();
        let cond_str = "{debug?--verbose:}".to_string();
        let positional = vec![&p0];
        let named = vec![&named_str];
        let conditional = vec![&cond_str];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert_eq!(filled.get("${0}").unwrap(), "first");
        assert_eq!(filled.get("{name}").unwrap(), "Alice");
        assert_eq!(filled.get("{debug?--verbose:}").unwrap(), "--verbose");
        assert_eq!(remaining, vec!["leftover"]);
    }

    #[test]
    fn pre_fill_remaining_includes_unmatched_args() {
        let args = vec!["x".to_string(), "y".to_string(), "z".to_string()];
        let positional: Vec<&String> = vec![];
        let conditional: Vec<&String> = vec![];
        let named: Vec<&String> = vec![];
        let (filled, remaining) = pre_fill_from_cli(&positional, &conditional, &named, &args);
        assert!(filled.is_empty());
        assert_eq!(remaining, vec!["x", "y", "z"]);
    }
}
