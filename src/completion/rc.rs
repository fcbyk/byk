//! 启动文件里的「byk 补全」块。
//!
//! 这是内置命令里唯一改**别人**文件的对象：只增删标记块、其余字节原样保留；符号链接
//! 写到目标（`temp + rename` 会把链接换成普通文件）；也认 `install.sh` 早期写的裸行。

use crate::i18n::{tr, trf};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 块的首尾。用完整句子而不是 `# >>> ... >>>`：rc 文件是给别人读的。
pub(crate) const BEGIN: &str =
    "# The following lines have been added by byk to enable byk cli completions.";
pub(crate) const END: &str = "# End of byk cli completions";

/// 文件里现在的状态。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// 没有补全，文件可能压根不存在。
    Missing,
    /// 标记块；行号从 1 开始，给人看。
    Block {
        start: usize,
        end: usize,
        /// 只找到开头没找到结尾：用户删过结尾行，或者手抄漏了。
        closed: bool,
    },
}

impl State {
    /// 补全在文件里的位置；没有补全时返回 `None`。拆出来是因为状态表要整句、
    /// 已安装提示只要括号里那半句。
    pub(crate) fn location(&self) -> Option<String> {
        match self {
            State::Missing => None,
            State::Block {
                start,
                closed: false,
                ..
            } => Some(trf!(
                "line {}, block not closed",
                "第 {} 行，块未闭合",
                start
            )),
            State::Block {
                start,
                end,
                closed: true,
                ..
            } if start == end => Some(trf!("line {}", "第 {} 行", start)),
            State::Block {
                start,
                end,
                closed: true,
                ..
            } => Some(trf!("lines {}-{}", "第 {}-{} 行", start, end)),
        }
    }

    /// 表格里那一行的取值。
    pub(crate) fn label(&self) -> String {
        match self.location() {
            Some(location) => trf!("installed ({})", "已安装（{}）", location),
            None => tr!("not installed", "未安装").to_string(),
        }
    }
}

/// 补全块的内容。
pub(crate) fn snippet(shell: &str) -> String {
    // PowerShell 的块不是 POSIX 语法：检查命令用 Get-Command，求值用 Invoke-Expression；
    // 外部命令的输出是行数组，得先 Out-String 聚成一份脚本文本。
    // 每条 body 都吞掉生成命令的 stderr：byk 缺失或接口不同时，补全是可选项，
    // 启动 shell 不该为此报错。
    let body = match shell {
        "pwsh" | "powershell" => format!(
            "if (Get-Command byk -ErrorAction SilentlyContinue) {{ byk cli.completion.script {shell} 2>$null | Out-String | Invoke-Expression }}"
        ),
        // fish 不支持 `<(...)` 进程替换，也没有 `then`：把脚本接进 `source` 的 stdin
        "fish" => format!(
            "if command -v byk >/dev/null 2>&1\n    byk cli.completion.script {shell} 2>/dev/null | source\nend"
        ),
        _ => format!(
            "if command -v byk >/dev/null 2>&1; then source <(byk cli.completion.script {shell} 2>/dev/null); fi"
        ),
    };
    format!("{BEGIN}\n{body}\n{END}")
}

/// 看一眼文件里有没有补全。
pub(crate) fn inspect(text: &str) -> State {
    let lines = split_lines(text);
    let mut begin = None;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = trim(line);
        if trimmed == BEGIN {
            begin.get_or_insert(index);
            continue;
        }
        if trimmed == END
            && let Some(start) = begin
        {
            return State::Block {
                start: start + 1,
                end: index + 1,
                closed: true,
            };
        }
    }

    // 只有开头：报未闭合，删的时候一路删到文件末尾，别把标记留在文件里
    if let Some(start) = begin {
        return State::Block {
            start: start + 1,
            end: lines.len(),
            closed: false,
        };
    }

    State::Missing
}

/// 保证文件里有当前 shell 的补全块：没有就追加，块内容旧了就原地换掉。
///
/// 已经是当前内容时返回 `None`；文件没有可加的空行或块体变化时返回新全文。
pub(crate) fn ensure(text: &str, shell: &str) -> Option<String> {
    let block = snippet(shell);
    match inspect(text) {
        State::Missing => Some(append(text, &block)),
        State::Block { start, end, .. } => replace(text, start, end, &block),
    }
}

/// 摘掉补全块；本来就没有时返回 `None`。
pub(crate) fn remove(text: &str) -> Option<String> {
    let (start, end) = match inspect(text) {
        State::Missing => return None,
        State::Block { start, end, .. } => (start, end),
    };

    let lines = split_lines(text);
    if start == 0 || start > lines.len() {
        return None;
    }

    // 块上方那个空行是 `append` 加的，跟着一起删；add/remove 来回跑不留残渣
    let mut first = start - 1;
    if first > 0 && is_blank(lines[first - 1]) {
        first -= 1;
    }
    let last = end.min(lines.len());

    let mut output = String::with_capacity(text.len());
    for line in &lines[..first] {
        output.push_str(line);
    }
    for line in &lines[last..] {
        output.push_str(line);
    }
    Some(output)
}

/// 读文件；不存在是正常状态，不是错误。
pub(crate) fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(trf!(
            "Failed to read {}: {}",
            "读取 {} 失败：{}",
            path.display(),
            error
        )),
    }
}

/// 原子写回，并且写到链接的目标上。
pub(crate) fn write(path: &Path, text: &str) -> Result<(), String> {
    let target = target_of(path)?;

    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| {
            trf!(
                "Failed to create {}: {}",
                "创建 {} 失败：{}",
                parent.display(),
                e
            )
        })?;
    }

    // rename 出来的新文件权限是 644；dotfiles 里的 rc 常是 600，得跟着原来走
    let permissions = fs::metadata(&target).ok().map(|meta| meta.permissions());
    let temp = temp_path(&target);

    fs::write(&temp, text).map_err(|e| {
        let _ = fs::remove_file(&temp);
        trf!(
            "Failed to write {}: {}",
            "写入 {} 失败：{}",
            temp.display(),
            e
        )
    })?;

    if let Some(permissions) = permissions
        && let Err(error) = fs::set_permissions(&temp, permissions)
    {
        let _ = fs::remove_file(&temp);
        return Err(trf!(
            "Failed to set permissions on {}: {}",
            "设置 {} 的权限失败：{}",
            temp.display(),
            error
        ));
    }

    // Windows 的 rename 不能覆盖已存在的目标（与 utils::json::write_object 同一处理）
    #[cfg(windows)]
    if target.exists() {
        let _ = fs::remove_file(&target);
    }

    fs::rename(&temp, &target).map_err(|e| {
        let _ = fs::remove_file(&temp);
        trf!(
            "Failed to write {}: {}",
            "写入 {} 失败：{}",
            target.display(),
            e
        )
    })
}

/// 链接要改的真实文件；不是链接就还是它自己。必须 `canonicalize`，否则 `rename`
/// 会把 dotfiles 里的链接换成普通文件，而且不会有任何提示。
fn target_of(path: &Path) -> Result<PathBuf, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => fs::canonicalize(path).map_err(|e| {
            trf!(
                "Failed to resolve symlink {}: {}\nHint: the link points at a file that does not exist",
                "解析符号链接 {} 失败：{}\n提示：链接指向的文件不存在",
                path.display(),
                e
            )
        }),
        Ok(_) => Ok(path.to_path_buf()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(path.to_path_buf()),
        Err(error) => Err(trf!(
            "Failed to inspect {}: {}",
            "检查 {} 失败：{}",
            path.display(),
            error
        )),
    }
}

/// 链接指向的绝对路径；不是链接时返回 `None`。
pub(crate) fn link_target(path: &Path) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_symlink() {
        return None;
    }
    fs::canonicalize(path).ok()
}

fn append(text: &str, block: &str) -> String {
    // 跟着文件自己的行尾走：CRLF 的 rc 里混进 LF 块，diff 会很难看
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = block.replace('\n', eol);

    let mut output = text.to_string();
    if output.is_empty() {
        return format!("{body}{eol}");
    }
    if !output.ends_with('\n') {
        output.push_str(eol);
    }
    // 与上一段隔开一行，但已经有了就不再添
    let blank = format!("{eol}{eol}");
    if !output.ends_with(&blank) {
        output.push_str(eol);
    }
    output.push_str(&body);
    output.push_str(eol);
    output
}

/// 按行切，每行带着自己的行尾符——重建时才能逐字节还原，不把 CRLF 洗成 LF。
fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split_inclusive('\n').collect()
}

fn trim(line: &str) -> &str {
    line.trim_end_matches('\n').trim_end_matches('\r').trim()
}

fn is_blank(line: &str) -> bool {
    trim(line).is_empty()
}

/// 把 `start..end` 行（1 起始、含端点）换成当前块；内容没变时返回 `None`。
fn replace(text: &str, start: usize, end: usize, block: &str) -> Option<String> {
    let lines = split_lines(text);
    if start == 0 || start > lines.len() {
        return None;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = format!("{}\n", block.replace('\n', eol));

    let mut output = String::with_capacity(text.len() + body.len());
    for line in &lines[..start - 1] {
        output.push_str(line);
    }
    output.push_str(&body);
    for line in &lines[end.min(lines.len())..] {
        output.push_str(line);
    }

    (output != text).then_some(output)
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZSH: &str = "if command -v byk >/dev/null 2>&1; then source <(byk cli.completion.script zsh 2>/dev/null); fi";
    const FISH: &str = "if command -v byk >/dev/null 2>&1\n    byk cli.completion.script fish 2>/dev/null | source\nend";

    #[test]
    fn missing_on_empty_file() {
        assert_eq!(inspect(""), State::Missing);
        assert_eq!(inspect("export FOO=1\n"), State::Missing);
    }

    #[test]
    fn finds_the_block_with_line_numbers() {
        let text = format!("line1\n\n{BEGIN}\n{ZSH}\n{END}\n");
        assert_eq!(
            inspect(&text),
            State::Block {
                start: 3,
                end: 5,
                closed: true,
            }
        );
        assert_eq!(inspect(&text).label(), "installed (lines 3-5)");
    }

    #[test]
    fn finds_a_single_line_block() {
        let text = format!("{BEGIN}\n{END}\n");
        assert_eq!(
            inspect(&text),
            State::Block {
                start: 1,
                end: 2,
                closed: true,
            }
        );
    }

    #[test]
    fn reports_an_unclosed_block() {
        let text = format!("export A=1\n{BEGIN}\n{ZSH}\n");
        let state = inspect(&text);
        assert_eq!(
            state,
            State::Block {
                start: 2,
                end: 3,
                closed: false,
            }
        );
        assert_eq!(state.label(), "installed (line 2, block not closed)");
    }

    #[test]
    fn the_markers_read_like_prose() {
        // 写在别人的 rc 里，得看得出是谁加的、到哪儿结束
        assert_eq!(
            snippet("zsh"),
            "# The following lines have been added by byk to enable byk cli completions.\n\
             if command -v byk >/dev/null 2>&1; then source <(byk cli.completion.script zsh 2>/dev/null); fi\n\
             # End of byk cli completions"
        );
    }

    #[test]
    fn powershell_snippet_uses_powershell_syntax() {
        assert_eq!(
            snippet("pwsh"),
            "# The following lines have been added by byk to enable byk cli completions.\n\
             if (Get-Command byk -ErrorAction SilentlyContinue) { byk cli.completion.script pwsh 2>$null | Out-String | Invoke-Expression }\n\
             # End of byk cli completions"
        );
        assert!(
            snippet("powershell").contains(
                "cli.completion.script powershell 2>$null | Out-String | Invoke-Expression"
            )
        );
    }

    #[test]
    fn fish_snippet_uses_fish_syntax() {
        // fish 没有 `<(...)` 进程替换，也没有 `then`：得用 `| source`
        assert_eq!(snippet("fish"), format!("{BEGIN}\n{FISH}\n{END}"));
        assert!(snippet("fish").contains("| source"));
        assert!(!snippet("fish").contains("<("));
    }

    #[test]
    fn an_unmarked_line_is_just_user_content() {
        assert_eq!(inspect(&format!("export A=1\n{ZSH}\n")), State::Missing);
    }

    #[test]
    fn markers_are_not_mistaken_for_a_legacy_line() {
        // 只有开头没有结尾时，不能让开头的标记行自己被当成裸行
        assert_eq!(
            inspect(&format!("{BEGIN}\n")),
            State::Block {
                start: 1,
                end: 1,
                closed: false,
            }
        );
    }

    #[test]
    fn ensure_appends_a_block_after_a_blank_line() {
        let text = ensure("export A=1\n", "zsh").unwrap();
        assert_eq!(text, format!("export A=1\n\n{BEGIN}\n{ZSH}\n{END}\n"));
    }

    #[test]
    fn ensure_does_not_double_the_blank_line() {
        let text = ensure("export A=1\n\n", "zsh").unwrap();
        assert_eq!(text, format!("export A=1\n\n{BEGIN}\n{ZSH}\n{END}\n"));
    }

    #[test]
    fn ensure_fixes_a_missing_final_newline() {
        let text = ensure("export A=1", "zsh").unwrap();
        assert_eq!(text, format!("export A=1\n\n{BEGIN}\n{ZSH}\n{END}\n"));
    }

    #[test]
    fn ensure_creates_the_block_in_an_empty_file() {
        assert_eq!(
            ensure("", "fish").unwrap(),
            format!("{BEGIN}\n{FISH}\n{END}\n")
        );
    }

    #[test]
    fn ensure_is_idempotent() {
        let once = ensure("", "zsh").unwrap();
        assert!(ensure(&once, "zsh").is_none());
        assert!(ensure(&format!("{BEGIN}\n{ZSH}\n{END}\n"), "zsh").is_none());
    }

    #[test]
    fn ensure_replaces_an_outdated_block_in_place() {
        let old = format!(
            "export A=1\n\n{BEGIN}\nif command -v byk >/dev/null 2>&1; then source <(byk -c print completion zsh); fi\n{END}\nexport B=2\n"
        );
        let updated = ensure(&old, "zsh").unwrap();
        assert_eq!(
            updated,
            format!("export A=1\n\n{BEGIN}\n{ZSH}\n{END}\nexport B=2\n")
        );
    }

    #[test]
    fn ensure_closes_an_unclosed_block() {
        let old = format!("export A=1\n\n{BEGIN}\n{ZSH}\n");
        let updated = ensure(&old, "zsh").unwrap();
        assert_eq!(updated, format!("export A=1\n\n{BEGIN}\n{ZSH}\n{END}\n"));
    }

    #[test]
    fn ensure_keeps_crlf_files_crlf() {
        let text = ensure("export A=1\r\n", "zsh").unwrap();
        assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
        assert!(text.ends_with("\r\n"));
    }

    #[test]
    fn remove_takes_the_block_and_its_blank_line() {
        let text = format!("export A=1\n\n{BEGIN}\n{ZSH}\n{END}\n");
        assert_eq!(remove(&text).unwrap(), "export A=1\n");
    }

    #[test]
    fn remove_round_trips_with_ensure() {
        let original = "export A=1\nexport B=2\n";
        let with_block = ensure(original, "zsh").unwrap();
        assert_eq!(remove(&with_block).unwrap(), original);
    }

    #[test]
    fn remove_cleans_an_unclosed_block_to_the_end() {
        let text = format!("export A=1\n\n{BEGIN}\n{ZSH}\n");
        assert_eq!(remove(&text).unwrap(), "export A=1\n");
    }

    #[test]
    fn remove_is_a_no_op_when_nothing_is_there() {
        assert!(remove("").is_none());
        assert!(remove("export A=1\n").is_none());
    }

    #[test]
    fn remove_leaves_the_rest_byte_for_byte() {
        // 只删紧邻块的那一个空行（`append` 加的），更上面的空行是用户的，留着
        let text = format!("  spaced  \n\n\n{BEGIN}\n{ZSH}\n{END}\n# tail\n");
        assert_eq!(remove(&text).unwrap(), "  spaced  \n\n# tail\n");
    }

    #[cfg(unix)]
    #[test]
    fn write_goes_through_a_symlink() {
        let temp = tempfile::tempdir().unwrap();
        let real_dir = temp.path().join("dotfiles");
        std::fs::create_dir_all(&real_dir).unwrap();
        let real = real_dir.join("zshrc");
        std::fs::write(&real, "export A=1\n").unwrap();

        let link = temp.path().join(".zshrc");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        write(&link, "export B=2\n").unwrap();

        // 链接还在，改的是目标
        let meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(meta.file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "export B=2\n");
        assert_eq!(
            link_target(&link),
            Some(std::fs::canonicalize(&real).unwrap())
        );
    }

    #[cfg(unix)]
    #[test]
    fn write_keeps_the_original_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(".zshrc");
        std::fs::write(&path, "x\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

        write(&path, "y\n").unwrap();

        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn write_leaves_no_temp_file_behind() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(".zshrc");

        write(&path, "x\n").unwrap();

        assert!(!temp_path(&path).exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x\n");
    }

    #[test]
    fn write_creates_missing_parents() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(".config").join("fish").join("config.fish");

        write(&path, "x\n").unwrap();

        assert!(path.is_file());
    }

    #[test]
    fn read_treats_a_missing_file_as_empty() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(read(&temp.path().join(".zshrc")).unwrap(), None);
    }
}
