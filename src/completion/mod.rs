//! Shell 补全：生成 zsh / bash / fish / PowerShell 的注册脚本，并回答 `complete` 查询。

pub(crate) mod address;
mod detect;
mod object;
pub(crate) mod ops;
mod rc;

use std::collections::{HashMap, HashSet};

use crate::i18n::{tr, trf};
use crate::model::{Command, MergedNode, Mode, PathLayout};
use crate::resolve;
use crate::utils::path::{display_path, resolve_working_dir};

pub fn generate(shell: &str) -> Result<(), String> {
    match shell {
        "zsh" => print_zsh(),
        "bash" => print_bash(),
        "fish" => print_fish(),
        // pwsh 与 Windows PowerShell 共用一份脚本，注册机制相同
        "powershell" | "pwsh" => print_powershell(),
        other => {
            return Err(trf!(
                "Unsupported shell: {}\n  Supported: zsh, bash, fish, powershell",
                "不支持的 shell：{}\n  支持：zsh、bash、fish、powershell",
                other
            ));
        }
    }
    Ok(())
}

/// 输出补全候选，一行一个。
///
/// `with_descriptions` 为 true 时，全局选项与文件 key 在候选后追加 tab 分隔的描述；
/// 文件 key 的描述是别名文件路径，别名候选的描述是命令或分组摘要（与帮助里的别名列表一致）。
///
/// `delegate`（只有 zsh 传）：命中末尾透传叶子时输出目标命令词表，而不是候选。
pub fn complete(args: &[String], layout: &PathLayout, with_descriptions: bool, delegate: bool) {
    let mut args = args.to_vec();
    let mut resolved = resolve_completion(&args, layout);

    // 叶子没有子层，候选本来就为空；只在此时才做一次完整查找到叶子
    if resolved.candidates.is_empty() && !resolved.files_fallback {
        let target = if object::is_object_mode(&args) {
            object::delegation_target(&args)
        } else {
            delegation_target(&args, layout)
        };
        if let Some(target) = target {
            if let Some(inner) = byk_target_words(&target, &args) {
                args = inner;
                resolved = resolve_completion(&args, layout);
            } else if delegate {
                println!("\x01delegate");
                for word in &target {
                    println!("{}", word);
                }
                return;
            }
        }
    }

    if resolved.files_fallback {
        println!("\x01files");
    }

    let descriptions = if with_descriptions {
        let mut descriptions = dynamic_descriptions(&resolved.candidates, layout);
        descriptions.extend(resolved.descriptions);
        descriptions
    } else {
        HashMap::new()
    };

    for candidate in &resolved.candidates {
        let line = format_candidate(
            candidate,
            with_descriptions,
            descriptions.get(candidate).map(String::as_str),
        );
        // `\x02` 前缀告诉 shell：补完这个候选不要追加空格（对象节点，等用户自己敲 `.`）。
        if resolved.no_space.contains(candidate) {
            println!("\x02{}", line);
        } else {
            println!("{}", line);
        }
    }
}

/// 补全结果：候选列表、别名候选的摘要描述、补完不加空格的候选。
struct ResolvedCompletion {
    candidates: Vec<String>,
    descriptions: HashMap<String, String>,
    no_space: HashSet<String>,
    /// 让 shell 追加原生文件路径补全（路径参数的当前位置没有后端候选）。
    files_fallback: bool,
}

/// 动态描述：文件 key 给别名文件路径。
fn dynamic_descriptions(candidates: &[String], layout: &PathLayout) -> HashMap<String, String> {
    file_key_descriptions(candidates, layout)
}

/// 文件 key → 展示用别名文件路径。
///
/// 文件 key 不含点号（`validate_filename` 拒绝带点号的 stem）。候选可能用了缩写
/// 前缀（`wor@`），这里还原成完整 key 再查文件路径，描述挂回候选本身。
fn file_key_descriptions(candidates: &[String], layout: &PathLayout) -> HashMap<String, String> {
    let scoped: Vec<(crate::model::Scope, &str, &String)> = candidates
        .iter()
        .filter_map(|candidate| {
            let (scope, rest) = layout.domains().parse(candidate)?;
            (!rest.contains('.')).then_some((scope, rest, candidate))
        })
        .collect();

    if scoped.is_empty() {
        return HashMap::new();
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let files: HashMap<String, String> =
        resolve::list_alias_files(&cwd, &crate::model::Scope::Work)
            .into_iter()
            .chain(resolve::list_alias_files(
                &layout.alias_dir(),
                &layout.default_scope(),
            ))
            .map(|(key, path)| (key, display_path(&path)))
            .collect();

    scoped
        .into_iter()
        .filter_map(|(scope, rest, candidate)| {
            let canonical = format!("{}{}", scope.token(), rest);
            files
                .get(&canonical)
                .map(|path| (candidate.clone(), path.clone()))
        })
        .collect()
}

/// 全局选项的静态描述；动态候选不在这里。
fn describe_in(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--help" | "-h" => Some(tr!("Print help", "打印帮助")),
        "--version" | "-V" => Some(tr!("Print version", "打印版本")),
        _ => None,
    }
}

fn format_candidate(
    candidate: &str,
    with_descriptions: bool,
    dynamic_description: Option<&str>,
) -> String {
    if !with_descriptions {
        return candidate.to_string();
    }

    match dynamic_description.or_else(|| describe_in(candidate)) {
        Some(description) => format!("{}\t{}", candidate, description),
        None => candidate.to_string(),
    }
}

/// 解析补全：产出候选与别名摘要描述，合并树只加载一次。
///
/// 第一个词是别名时只在第一词位置补。
fn resolve_completion(args: &[String], layout: &PathLayout) -> ResolvedCompletion {
    let Some((partial, prev)) = args.split_last() else {
        // 无参数：焦点在第一个词
        return top_level_completion("", layout);
    };

    if prev.is_empty() {
        if partial.contains('.') {
            return object::complete(args, layout);
        }
        return top_level_completion(partial, layout);
    }

    // 通用选项终止符之后，顶层以 `-` 开头的别名也进入正常候选。
    if prev.first().map(String::as_str) == Some("--") {
        return merged_top_level_completion(partial, layout);
    }

    // 第一词含点即对象模式；与别名合并空间无关。
    if object::is_object_mode(args) {
        return object::complete(args, layout);
    }

    if let Some((candidates, descriptions)) = merged_path_completion(prev, partial, layout) {
        return ResolvedCompletion {
            candidates,
            descriptions,
            no_space: HashSet::new(),
            files_fallback: false,
        };
    }
    ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
        no_space: HashSet::new(),
        files_fallback: false,
    }
}

/// 合并空间空格寻址的补全：`prev` 能沿合并树空格段下钻到某个节点时，
/// 补全该节点子层的 key（空格分隔），并附带节点摘要。
fn merged_path_completion(
    prev: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Option<(Vec<String>, HashMap<String, String>)> {
    let merged = resolve::load_merged(layout);
    let mut current: &HashMap<String, MergedNode> = &merged;
    for part in prev {
        let node = current.get(part)?;
        current = &node.children;
    }

    Some(collect_node_completion(current, partial))
}

/// 末尾透传推断：返回目标词表（字面前缀 + 光标前参数）；其他占位符位置不固定，不委派。
fn delegation_target(args: &[String], layout: &PathLayout) -> Option<Vec<String>> {
    let (_, prev) = args.split_last()?;
    if prev.is_empty() {
        return None;
    }

    let hit = resolve::lookup(layout, prev).ok()?;

    if hit.resolved.definition.mode == Mode::Interactive {
        return None;
    }

    // zsh 的 `_normal` 在 shell 当前目录里跑；`--cwd` 不同就会补到别的仓库
    let config_dir = hit.resolved.source_path.as_deref().and_then(|p| p.parent());
    let cwd = resolve_working_dir(hit.resolved.definition.cwd.as_deref(), config_dir);
    if !same_dir(&cwd) {
        return None;
    }

    // 直接执行数组不解析占位符、忽略多余参数，没有可委派的动态补全
    let Command::Shell(command) = &hit.resolved.definition.command else {
        return None;
    };
    let mut target = passthrough_prefix(command)?;
    target.extend(hit.remaining.iter().cloned());
    Some(target)
}

/// 目标是 byk 自己的命令行时，返回 byk 之后接上待补词的那串词。
///
/// 这条命令行不能交给 shell：`_normal` 还会派发回 `_byk`，只能原地再解析一次。
fn byk_target_words(target: &[String], args: &[String]) -> Option<Vec<String>> {
    if target.first().map(String::as_str) != Some("byk") {
        return None;
    }

    let mut words = target[1..].to_vec();
    words.push(args.last()?.clone());
    Some(words)
}

/// 命令末尾是独立的 `${args}` / `${...args}` 时，返回它前面的字面词。
fn passthrough_prefix(command: &str) -> Option<Vec<String>> {
    let mut words: Vec<&str> = command.split_whitespace().collect();
    let last = words.pop()?;
    if !matches!(last, "${args}" | "${...args}") {
        return None;
    }
    if words.is_empty() || !words.iter().all(|word| is_literal_command_word(word)) {
        return None;
    }
    // `FOO=1 cmd` 的前置赋值在 `_normal` 里派发不到命令
    if words[0].contains('=') {
        return None;
    }
    Some(words.into_iter().map(str::to_string).collect())
}

/// 补全目标里的字面词：引号、变量、重定向、通配符都视为动态内容，不委派。
fn is_literal_command_word(word: &str) -> bool {
    !word.is_empty()
        && !word.chars().any(|c| {
            matches!(
                c,
                '\\' | '\''
                    | '"'
                    | '`'
                    | '$'
                    | '{'
                    | '}'
                    | '|'
                    | '&'
                    | ';'
                    | '<'
                    | '>'
                    | '('
                    | ')'
                    | '*'
                    | '?'
                    | '['
                    | ']'
                    | '~'
            )
        })
}

fn same_dir(dir: &std::path::Path) -> bool {
    let Ok(cwd) = std::env::current_dir() else {
        return false;
    };
    let canonical =
        |path: &std::path::Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    canonical(dir) == canonical(&cwd)
}

const GLOBAL_FLAGS: &[&str] = &["--version", "-V", "--help", "-h"];

/// 顶层补全：全局开关与顶级别名（合并树 key）。
///
/// 文件地址不在第一词的位置。
fn top_level_completion(partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    if partial.starts_with('-') {
        return ResolvedCompletion {
            candidates: GLOBAL_FLAGS
                .iter()
                .filter(|f| f.starts_with(partial))
                .map(|f| f.to_string())
                .collect(),
            descriptions: HashMap::new(),
            no_space: HashSet::new(),
            files_fallback: false,
        };
    }

    merged_top_level_completion(partial, layout)
}

/// 补全顶级命令：只列合并树里的顶层 key，并附带节点摘要。
///
/// 只列合并树里的顶层可执行别名；文件地址不混进这张菜单。
fn merged_top_level_completion(partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    let merged = resolve::load_merged(layout);
    let mut result = ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
        no_space: HashSet::new(),
        files_fallback: false,
    };
    collect_node_completion_into(&merged, partial, &mut result);
    result
}

fn collect_node_completion(
    nodes: &HashMap<String, MergedNode>,
    partial: &str,
) -> (Vec<String>, HashMap<String, String>) {
    let mut result = ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
        no_space: HashSet::new(),
        files_fallback: false,
    };
    collect_node_completion_into(nodes, partial, &mut result);
    (result.candidates, result.descriptions)
}

fn collect_node_completion_into(
    nodes: &HashMap<String, MergedNode>,
    partial: &str,
    result: &mut ResolvedCompletion,
) {
    for (key, node) in nodes {
        if !key.starts_with(partial) {
            continue;
        }
        result.candidates.push(key.clone());
        if let Some(summary) = resolve::node_summary(node) {
            result.descriptions.insert(key.clone(), summary);
        }
    }
    result.candidates.sort();
    result.candidates.dedup();
}

#[cfg(test)]
fn candidates(args: &[String], layout: &PathLayout) -> Vec<String> {
    resolve_completion(args, layout).candidates
}

#[cfg(test)]
fn get_completions(partial: &str, layout: &PathLayout) -> Vec<String> {
    top_level_completion(partial, layout).candidates
}

#[cfg(test)]
fn get_top_level_completions(partial: &str, layout: &PathLayout) -> Vec<String> {
    merged_top_level_completion(partial, layout).candidates
}

/// zsh 脚本。单独放常量，免得 `print!` 的格式串把每个 `{}` 都当占位符。
const ZSH: &str = r##"_byk() {
    local -a lines target items nospace
    local line value desc item nospace_flag=0 files=0 tab=$'\t'

    lines=( ${(f)"$(byk cli.completion.candidates --delegate --with-descriptions -- "${(@)words[2,CURRENT]}" 2>/dev/null)"} )

    if (( ${#lines} )) && [[ ${lines[1]} == $'\x01'delegate ]]; then
        target=( "${(@)lines[2,-1]}" )
        # 目标自己都没有补全函数时别接手：`_normal` 只会退回拿本目录的文件来补
        if [[ -z ${_comps[${target[1]:t}]-} ]]; then
            _comp_mesg=yes
            return
        fi
        words=( "${(@)target}" "${(@)words[CURRENT,-1]}" )
        (( CURRENT = ${#target} + 1 ))
        _normal
        return
    fi

    if (( ${#lines} )) && [[ ${lines[1]} == $'\x01'files ]]; then
        files=1
        lines=( "${(@)lines[2,-1]}" )
    fi

    for line in "${lines[@]}"; do
        [[ -z ${line} ]] && continue
        nospace_flag=0
        if [[ ${line} == $'\x02'* ]]; then
            nospace_flag=1
            line=${line#$'\x02'}
        fi
        value=${line%%${tab}*}
        if [[ ${line} == *${tab}* ]]; then
            desc=${line#*${tab}}
            item="${value//:/\\:}:${desc}"
        else
            item="${value}"
        fi
        # 对象节点（如 cli.skill）补完不加空格，等用户自己敲 `.` 接着下钻
        if (( nospace_flag )); then
            nospace+=("${item}")
        else
            items+=("${item}")
        fi
    done

    if (( ${#nospace} && ${#items} )); then
        _describe 'byk' items -- nospace -S ''
    elif (( ${#nospace} )); then
        _describe 'byk' nospace -S ''
    elif (( ${#items} )); then
        _describe 'byk' items
    elif (( ! files )); then
        # 没有候选就是没有：不置这个标记，comp 会接着拿当前目录的文件来补
        _comp_mesg=yes
    fi
    if (( files )); then
        _files
    fi
}

# compdef 属于 compsys，只有 compinit 跑过才存在；macOS 默认没有，就地初始化一次
if (( $+functions[compdef] )); then
    compdef _byk byk
else
    autoload -Uz compinit && compinit -C
    compdef _byk byk
fi
"##;

fn print_zsh() {
    print!("{}", ZSH);
}

fn print_bash() {
    print!(
        r##"_byk_completion() {{
    local i cur="" w glue=0 line flag files=0
    local -a words flags
    # Git Bash 的 COMP_WORDBREAKS 含 @：`work@demo` 在 COMP_WORDS 里被切成
    # local / @ / demo。纯分隔符拼回前一个词，紧跟其后的部分也接着拼
    for ((i = 1; i <= COMP_CWORD; i++)); do
        w="${{COMP_WORDS[i]}}"
        if [[ -z $w ]]; then
            # 光标贴在分隔符后面时，这个空块仍属于同一个词
            if (( glue )) && [[ ${{COMP_LINE:COMP_POINT-1:1}} != [[:blank:]] ]]; then
                glue=0
                continue
            fi
            [[ -n $cur ]] && words+=("$cur")
            words+=("")
            cur=""
            continue
        fi
        if [[ -n $COMP_WORDBREAKS && -z ${{w//[$COMP_WORDBREAKS]/}} ]]; then
            cur+="$w"
            glue=1
            continue
        fi
        if (( glue )); then
            cur+="$w"
            glue=0
        else
            [[ -n $cur ]] && words+=("$cur")
            cur="$w"
        fi
    done
    [[ -n $cur ]] && words+=("$cur")
    cur=""
    (( ${{#words[@]}} )) && cur="${{words[${{#words[@]}}-1]}}"
    COMPREPLY=()
    while IFS= read -r line; do
        [[ -z $line ]] && continue
        if [[ $line == $'\x01'files ]]; then
            files=1
            continue
        fi
        flag=0
        if [[ $line == $'\x02'* ]]; then
            flag=1
            line=${{line#$'\x02'}}
        fi
        if [[ $line == "$cur"* ]]; then
            COMPREPLY+=("$line")
            flags+=("$flag")
        fi
    done < <(byk cli.completion.candidates -- "${{words[@]}}" 2>/dev/null)
    # readline 从最后一个词分隔符（Git Bash 里是 @）开始替换；候选里重复的前缀
    # 要摘掉，否则 `work@` + `work@config` 会变成 `work@work@config`
    local prefix=""
    if [[ -n $COMP_WORDBREAKS && -n $cur ]]; then
        local head="${{cur%[$COMP_WORDBREAKS]*}}"
        [[ $head != "$cur" ]] && prefix="$head"
    fi
    if [[ -n $prefix ]]; then
        for i in "${{!COMPREPLY[@]}}"; do
            [[ ${{COMPREPLY[i]}} == "$prefix"* ]] && COMPREPLY[i]="${{COMPREPLY[i]#"$prefix"}}"
        done
    fi
    if (( files )); then
        if [[ ${{#COMPREPLY[@]}} -eq 0 ]] && type compopt >/dev/null 2>&1; then
            compopt -o default
            return
        fi
        COMPREPLY+=($(compgen -f -- "$cur"))
        return
    fi
    # 对象节点候选补完不能加空格，等用户自己敲 `.`；bash 3.2 没有 compopt
    if [[ ${{#COMPREPLY[@]}} -eq 1 && ${{flags[0]:-0}} -eq 1 ]] && type compopt >/dev/null 2>&1; then
        compopt -o nospace
    fi
}}

complete -F _byk_completion byk
"##
    );
}

fn print_fish() {
    print!(
        r##"function _byk_completions
    set -l words (commandline -cp | string split ' ')
    set -e words[1]
    set -l lines (byk cli.completion.candidates -- "$words" 2>/dev/null | string replace -r '^\x02' '')
    if test (count $lines) -gt 0
        if string match -q -r '^\x01files$' -- "$lines[1]"
            set -e lines[1]
            set -l token $words[-1]
            for candidate in $token*
                if test -d "$candidate"
                    echo "$candidate/"
                else
                    echo "$candidate"
                end
            end
        end
    end
    for line in $lines
        echo "$line"
    end
end

complete -c byk -f -a "(_byk_completions)"
"##
    );
}

/// PowerShell 的注册脚本。单独放常量：脚本里满是 `{}`，进 `print!` 的格式串
/// 就得全部转义，漏一个就是运行时 panic。
///
/// 只留 ASCII：PowerShell 5.1 用控制台代码页解码外部命令的 stdout，中文注释在
/// 中文 Windows（936）上会变成乱码，连大括号配对都能被拆散。
const POWERSHELL: &str = r##"if (Get-Command byk -ErrorAction SilentlyContinue) {
    Register-ArgumentCompleter -Native -CommandName byk -ScriptBlock {
        param($wordToComplete, $commandAst, $cursorPosition)
        $words = @(@($commandAst.CommandElements) | Select-Object -Skip 1 | ForEach-Object {
            if ($null -ne $_.Value) { [string]$_.Value } else { $_.Extent.Text }
        })
        # byk prints UTF-8; 5.1 decodes native stdout with the console code page.
        # Switch to UTF-8 for this call and put the previous page back right after.
        $previous = [Console]::OutputEncoding
        $switched = $previous.CodePage -ne 65001
        if ($switched) { try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch {} }
        try {
            $arguments = @('cli.completion.candidates', '--with-descriptions')
            # An empty wordToComplete means the cursor sits after a space. 5.1 drops
            # empty arguments to native commands, so let the backend append the word.
            if ($wordToComplete -eq '') { $arguments += '--after-space' }
            $arguments += '--'
            $arguments += $words
            $lines = @(& byk @arguments 2>$null)
        } catch {
            # byk is gone mid-session: a missing native command throws
            # CommandNotFoundException, which 2>$null does not hide. Offer nothing.
            return
        } finally {
            if ($switched) { try { [Console]::OutputEncoding = $previous } catch {} }
        }
        $files = $false
        if ($lines.Count -gt 0 -and $lines[0] -eq "$([char]1)files") {
            $files = $true
            $lines = @($lines | Select-Object -Skip 1)
        }
        foreach ($line in $lines) {
            if (-not $line) { continue }
            if ($line[0] -eq [char]2) { $line = $line.Substring(1) }
            $pair = $line -split "`t", 2
            $tooltip = if ($pair.Count -gt 1) { $pair[1] } else { $pair[0] }
            [System.Management.Automation.CompletionResult]::new($pair[0], $pair[0], 'ParameterValue', $tooltip)
        }
        if ($files) {
            [System.Management.Automation.CompletionCompleters]::CompleteFilename($wordToComplete)
        }
    }
}
"##;

fn print_powershell() {
    print!("{}", POWERSHELL);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    /// 创建临时目录布局，写入待测别名文件。
    struct TestEnv {
        /// 持有临时目录，Drop 时整棵删除
        _temp: tempfile::TempDir,
        layout: PathLayout,
    }

    impl TestEnv {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let alias_dir = temp.path().join("alias");
            let root_dir = temp.path().to_path_buf();

            fs::create_dir_all(&alias_dir).unwrap();

            let layout = PathLayout::from_dirs(root_dir.clone(), alias_dir);

            TestEnv {
                _temp: temp,
                layout,
            }
        }

        /// 在 alias_dir 中创建一个 .byk.json 文件。
        fn add_alias_file(&self, stem: &str, content: &serde_json::Value) {
            let path = self.layout.alias_dir().join(format!("{}.byk.json", stem));
            fs::write(&path, serde_json::to_string_pretty(content).unwrap()).unwrap();
        }
    }

    #[test]
    fn top_level_excludes_file_namespaces() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        let completions = get_top_level_completions("", &env.layout);
        // 文件 key 属于 `file` 的地址语法，只在 @ 前缀下出现
        assert!(!completions.iter().any(|c| c.starts_with('@')));
        // merge 树中的顶 key 仍然列出
        assert!(completions.contains(&"deploy".to_string()));
        assert!(completions.contains(&"build".to_string()));
    }

    #[test]
    fn top_level_filter_by_prefix() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"test": "echo test", "task": "echo task"}));
        let completions = get_top_level_completions("te", &env.layout);
        assert!(completions.contains(&"test".to_string()));
        assert!(!completions.contains(&"task".to_string()));
    }

    #[test]
    fn top_level_offers_options_and_aliases_only() {
        let env = TestEnv::new();
        let completions = get_completions("", &env.layout);

        // 顶层只补别名与全局开关
        for name in ["add", "file", "print", "remove"] {
            assert!(!completions.contains(&name.to_string()), "{name}");
        }
        // 文件地址不是第一词
        assert!(!completions.iter().any(|c| c.contains('@')));
    }

    #[test]
    fn top_level_filters_by_prefix() {
        let env = TestEnv::new();

        assert!(get_completions("fi", &env.layout).is_empty());
        assert!(get_completions("wor", &env.layout).is_empty());
    }

    #[test]
    fn aliases_complete_alongside_commands() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"workspace": "echo ws"}));

        let completions = get_completions("work", &env.layout);
        assert_eq!(completions, vec!["workspace".to_string()]);
    }

    #[test]
    fn top_level_completion_describes_leaves_and_groups() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({
                "build": "echo build",
                "deploy": {"--desc": "发布", "prod": "echo prod", "dev": "echo dev"}
            }),
        );

        let resolved = resolve_completion(&words(&[""]), &env.layout);

        assert!(resolved.candidates.contains(&"build".to_string()));
        assert_eq!(
            resolved.descriptions.get("build").map(String::as_str),
            Some("echo build")
        );
        assert!(resolved.candidates.contains(&"deploy".to_string()));
        assert_eq!(
            resolved.descriptions.get("deploy").map(String::as_str),
            Some("发布 #2")
        );
    }

    #[test]
    fn merged_path_completion_describes_children() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({"deploy": {"prod": "echo prod", "dev": "echo dev"}}),
        );

        let resolved = resolve_completion(&words(&["deploy", ""]), &env.layout);

        assert_eq!(
            resolved.candidates,
            vec!["dev".to_string(), "prod".to_string()]
        );
        assert_eq!(
            resolved.descriptions.get("dev").map(String::as_str),
            Some("echo dev")
        );
    }

    #[test]
    fn a_builtin_name_is_an_alias_name_at_the_first_word() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"file": "echo mine"}));

        // 名字自由了：磁盘上有就叫这个名字，同名的命令不再把它挤掉
        assert_eq!(get_completions("fi", &env.layout), vec!["file".to_string()]);
    }

    #[test]
    fn top_level_has_no_file_addresses() {
        // 顶层补全不含文件地址
        let env = TestEnv::new();
        let completions = get_completions("", &env.layout);
        assert!(!completions.iter().any(|c| c.contains('@')));
    }

    #[test]
    fn merged_path_completes_children() {
        let env = TestEnv::new();
        env.add_alias_file(
            "default",
            &json!({
                "deploy": {
                    "prod": "deploy-prod.sh",
                    "dev": "deploy-dev.sh"
                }
            }),
        );
        // 空格寻址：`byk deploy <TAB>` 补子层 key，`deploy` 本身是中间节点
        assert_eq!(
            candidates(&words(&["deploy", ""]), &env.layout),
            vec!["dev".to_string(), "prod".to_string()]
        );
    }

    #[test]
    fn merged_path_filters_by_partial() {
        let env = TestEnv::new();
        env.add_alias_file(
            "default",
            &json!({
                "deploy": {
                    "prod": "deploy-prod.sh",
                    "dev": "deploy-dev.sh",
                    "preview": "deploy-preview.sh"
                }
            }),
        );
        assert_eq!(
            candidates(&words(&["deploy", "pr"]), &env.layout),
            vec!["preview".to_string(), "prod".to_string()]
        );
    }

    #[test]
    fn merged_path_invalid_segment_returns_empty() {
        let env = TestEnv::new();
        assert!(candidates(&words(&["nonexistent", ""]), &env.layout).is_empty());
    }

    #[test]
    fn nested_alias_bare_dot_returns_empty() {
        // 前导点号没有路径前缀，不产生候选。
        let env = TestEnv::new();
        env.add_alias_file(
            "default",
            &json!({"git": {"tag": "git tag"}, "dev": "cargo run"}),
        );
        assert!(get_completions(".", &env.layout).is_empty());
        assert!(get_completions(".g", &env.layout).is_empty());
        assert!(candidates(&words(&["."]), &env.layout).is_empty());
        assert!(candidates(&words(&[".gi"]), &env.layout).is_empty());
    }

    /// 把命令行词表转成 `complete` 收到的 `args`。
    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn candidates_no_words_completes_first_word() {
        let env = TestEnv::new();
        env.add_alias_file("demo", &json!({"hello": "echo hi"}));
        let result = candidates(&words(&[]), &env.layout);
        assert!(result.contains(&"hello".to_string()));
    }

    #[test]
    fn candidates_first_word_partial() {
        let env = TestEnv::new();
        env.add_alias_file("demo", &json!({"hello": "echo hi", "hi": "echo hi"}));
        assert_eq!(candidates(&words(&["h"]), &env.layout), vec!["hello", "hi"]);
    }

    #[test]
    fn candidates_group_name_itself_is_still_offered() {
        let env = TestEnv::new();
        env.add_alias_file("default", &json!({"rust": {"build": "cargo build"}}));
        // 还没敲空格：第一个词位置照常补组名，敲完空格再补子项
        assert_eq!(candidates(&words(&["rus"]), &env.layout), vec!["rust"]);
    }

    #[test]
    fn candidates_after_group_word_completes_children() {
        // 空格寻址：`byk rust <TAB>` 补子层 key，`byk rust b` 过滤前缀
        let env = TestEnv::new();
        env.add_alias_file(
            "default",
            &json!({"rust": {"build": "cargo build", "test": "cargo test"}}),
        );
        assert_eq!(
            candidates(&words(&["rust", ""]), &env.layout),
            vec!["build".to_string(), "test".to_string()]
        );
        assert_eq!(
            candidates(&words(&["rust", "b"]), &env.layout),
            vec!["build".to_string()]
        );
    }

    #[test]
    fn candidates_after_dotted_word_returns_empty() {
        // 点号不是嵌套分隔符，`rust.build` 不是可执行路径。
        let env = TestEnv::new();
        env.add_alias_file("default", &json!({"rust": {"build": "cargo build"}}));
        assert!(candidates(&words(&["rust.build", ""]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_after_leaf_word_returns_empty() {
        let env = TestEnv::new();
        env.add_alias_file("default", &json!({"hello": "echo hello"}));
        assert!(candidates(&words(&["hello", ""]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_flag_after_word_returns_empty() {
        // `byk hello --help` 里的 --help 属于目标命令，不是 byk 的选项
        let env = TestEnv::new();
        env.add_alias_file("default", &json!({"hello": "echo hello"}));
        assert!(candidates(&words(&["hello", "--h"]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_unknown_word_returns_empty() {
        let env = TestEnv::new();
        assert!(candidates(&words(&["nope", ""]), &env.layout).is_empty());
    }

    #[test]
    fn get_completions_flag_prefix() {
        let env = TestEnv::new();
        let result = get_completions("--v", &env.layout);
        assert_eq!(result, vec!["--version".to_string()]);
    }

    #[test]
    fn get_completions_empty_delegates_to_top_level() {
        let env = TestEnv::new();
        env.add_alias_file("demo", &json!({"hello": "echo hi"}));
        let result = get_completions("", &env.layout);
        // 只有别名；文件作用域不在空输入里出现
        assert!(result.contains(&"hello".to_string()));
        assert!(!result.iter().any(|c| c.starts_with('@')));
        assert!(!result.contains(&"file".to_string()));
    }

    #[test]
    fn get_completions_offer_only_live_global_flags() {
        let env = TestEnv::new();
        // 全局选项只剩 --version / --help
        assert!(get_completions("--s", &env.layout).is_empty());
        assert!(get_completions("--p", &env.layout).is_empty());
        assert!(get_completions("--c", &env.layout).is_empty());
        assert!(get_completions("--co", &env.layout).is_empty());
        assert_eq!(
            get_completions("--v", &env.layout),
            vec!["--version".to_string()]
        );
    }

    #[test]
    fn a_file_address_is_not_a_first_word() {
        // 第一词位置的 `alias@` 没有候选
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        assert!(get_completions("alias@r", &env.layout).is_empty());
    }

    #[test]
    fn get_completions_dotted_word_falls_back_to_top_level() {
        // 点号不是嵌套分隔符：`deploy.pr` 落到顶层前缀过滤，无候选。
        let env = TestEnv::new();
        env.add_alias_file(
            "default",
            &json!({
                "deploy": {
                    "prod": "deploy-prod.sh",
                    "dev": "deploy-dev.sh"
                }
            }),
        );
        let completions = get_completions("deploy.pr", &env.layout);
        assert!(completions.is_empty());
    }

    #[test]
    fn global_options_have_descriptions() {
        for flag in GLOBAL_FLAGS {
            assert!(describe_in(flag).is_some(), "{flag}");
        }
    }

    #[test]
    fn format_candidate_plain_and_described() {
        assert_eq!(format_candidate("--help", false, None), "--help");
        assert_eq!(format_candidate("--help", true, None), "--help\tPrint help");
        assert_eq!(format_candidate("build", true, None), "build");
        assert_eq!(format_candidate("init", true, None), "init");
        assert_eq!(
            format_candidate("alias@release", true, Some("~/.byk/alias/release.byk.json")),
            "alias@release\t~/.byk/alias/release.byk.json"
        );
        assert_eq!(
            format_candidate("alias@release", false, Some("ignored")),
            "alias@release"
        );
    }

    #[test]
    fn file_key_descriptions_use_display_path() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        let descriptions = file_key_descriptions(&["alias@release".to_string()], &env.layout);
        let path = descriptions
            .get("alias@release")
            .expect("path for alias@release");
        assert!(path.ends_with("release.byk.json"));
        assert!(!path.contains('\\'));
    }

    #[test]
    fn file_key_descriptions_skip_unrelated_candidates() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        assert!(file_key_descriptions(&["build".to_string()], &env.layout).is_empty());
        assert!(
            file_key_descriptions(&["work@release.deploy".to_string()], &env.layout).is_empty()
        );
    }

    #[test]
    fn powershell_script_stays_ascii() {
        // PowerShell 5.1 按控制台代码页解码外部命令的 stdout；936 下非 ASCII
        // 注释会变乱码，连大括号配对都能被拆散，脚本当场语法错误
        assert!(POWERSHELL.is_ascii());
    }

    #[test]
    fn delegate_needs_trailing_passthrough() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({
                "hello": "git branch ${args}",
                "rest": "git branch ${...args}",
                "plain": "git branch",
                "idx": "tool -n ${0}",
                "named": "tool -n {0}",
                "shell": "tool ${HOME} ${args}",
                "loop": "byk ${args}",
                "ask": {"--cmd": "tool ${args}", "--mode": "interactive"},
                "here": {"--cmd": "tool ${args}", "--cwd": "/"}
            }),
        );

        assert_eq!(
            delegation_target(&words(&["hello", ""]), &env.layout),
            Some(words(&["git", "branch"]))
        );
        assert_eq!(
            delegation_target(&words(&["hello", "foo", ""]), &env.layout),
            Some(words(&["git", "branch", "foo"]))
        );
        assert_eq!(
            delegation_target(&words(&["rest", ""]), &env.layout),
            Some(words(&["git", "branch"]))
        );

        for key in ["plain", "idx", "named", "shell", "ask", "here"] {
            assert_eq!(
                delegation_target(&words(&[key, ""]), &env.layout),
                None,
                "{key}"
            );
        }
        // 目标是 byk 自己：照样算出来，只是不交给 shell
        assert_eq!(
            delegation_target(&words(&["loop", ""]), &env.layout),
            Some(words(&["byk"]))
        );
    }

    #[test]
    fn byk_target_words_keep_the_partial() {
        // `byk ${args}`：byk 之后没有字面词，只剩正在补的那个
        assert_eq!(
            byk_target_words(&words(&["byk"]), &words(&["x", "fi"])),
            Some(words(&["fi"]))
        );
        // 不是 byk 的命令行还是交给 shell
        assert_eq!(
            byk_target_words(&words(&["git", "branch"]), &words(&["x", ""])),
            None
        );
    }

    #[test]
    fn delegate_expands_variables_first() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({
                "--var": {"TOOL": "tool --flag"},
                "v": "${TOOL} ${args}",
                "dir": "${byk_dir} ${args}"
            }),
        );

        assert_eq!(
            delegation_target(&words(&["v", ""]), &env.layout),
            Some(words(&["tool", "--flag"]))
        );
        // 内置变量在扫描期已展开，补全看到的是字面命令名
        let expanded = resolve::render_command(
            &resolve::lookup(&env.layout, &words(&["dir"]))
                .unwrap()
                .resolved
                .definition
                .command,
        );
        let literal = expanded.split_whitespace().next().unwrap();
        // Windows 的路径带反斜杠，不是字面命令词，zsh 也派发不到
        #[cfg(windows)]
        assert_eq!(
            delegation_target(&words(&["dir", ""]), &env.layout),
            None,
            "{literal}"
        );
        #[cfg(unix)]
        assert_eq!(
            delegation_target(&words(&["dir", ""]), &env.layout),
            Some(words(&[literal]))
        );
    }

    #[test]
    fn delegate_skips_groups_and_unknowns() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"grp": {"sub": "echo hi"}}));

        assert_eq!(delegation_target(&words(&["grp", ""]), &env.layout), None);
        assert_eq!(delegation_target(&words(&["nope", ""]), &env.layout), None);
    }

    #[test]
    fn object_path_lists_direct_children_without_dots() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["cli."]), &env.layout);
        assert_eq!(
            resolved.candidates,
            vec![
                "cli.alias",
                "cli.command",
                "cli.completion",
                "cli.hash",
                "cli.help",
                "cli.lang",
                "cli.main",
                "cli.paths",
                "cli.proxy",
                "cli.skill",
            ]
        );
        // 对象节点补完不加空格（用户自己敲点），可调用叶子正常加空格
        assert!(resolved.no_space.contains("cli.alias"));
        assert!(resolved.no_space.contains("cli.hash"));
        assert!(!resolved.no_space.contains("cli.help"));
        assert!(!resolved.no_space.contains("cli.lang"));
    }

    #[test]
    fn object_path_descends_and_filters_by_prefix() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["cli.skill."]), &env.layout),
            vec!["cli.skill.help", "cli.skill.install", "cli.skill.print"]
        );
        assert_eq!(
            candidates(&words(&["cli.c"]), &env.layout),
            vec!["cli.command", "cli.completion"]
        );
        assert_eq!(
            candidates(&words(&["cli.sk"]), &env.layout),
            vec!["cli.skill"]
        );
        assert_eq!(
            candidates(&words(&["cli.skill.in"]), &env.layout),
            vec!["cli.skill.install"]
        );

        let alias = candidates(&words(&["alias."]), &env.layout);
        assert!(alias.contains(&"alias.domain".to_string()));
        assert!(alias.contains(&"alias.help".to_string()));
        let nested = candidates(&words(&["cli.alias."]), &env.layout);
        assert!(nested.contains(&"cli.alias.domain".to_string()));
        assert!(nested.contains(&"cli.alias.legacyResolve".to_string()));
    }

    #[test]
    fn object_path_keeps_abbreviated_parent_in_candidates() {
        let env = TestEnv::new();
        assert_eq!(candidates(&words(&["c.sk"]), &env.layout), vec!["c.skill"]);
        let root = candidates(&words(&["c."]), &env.layout);
        assert!(root.contains(&"c.hash".to_string()));
        assert!(root.contains(&"c.help".to_string()));
        // shell 按当前词前缀过滤，候选必须保留用户已敲的缩写父路径
        assert!(root.iter().all(|candidate| candidate.starts_with("c.")));
        let nested = candidates(&words(&["cli.sk."]), &env.layout);
        assert_eq!(
            nested,
            vec!["cli.sk.help", "cli.sk.install", "cli.sk.print"]
        );
        assert!(
            nested
                .iter()
                .all(|candidate| candidate.starts_with("cli.sk."))
        );
        assert!(candidates(&words(&["nope."]), &env.layout).is_empty());
        assert!(candidates(&words(&["cli.nope."]), &env.layout).is_empty());
        assert!(candidates(&words(&["cli.."]), &env.layout).is_empty());
    }

    #[test]
    fn object_path_candidates_carry_description() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["cli.skill."]), &env.layout);
        let description = resolved
            .descriptions
            .get("cli.skill.install")
            .expect("description for cli.skill.install");
        assert!(!description.is_empty());
        assert!(!description.contains('\n'));
    }

    #[test]
    fn enum_values_complete_for_fixed_signature_functions() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["cli.lang", ""]), &env.layout),
            vec!["zh", "en", "auto", "code="]
        );
        assert_eq!(
            candidates(&words(&["cli.lang", "z"]), &env.layout),
            vec!["zh"]
        );
        assert_eq!(
            candidates(&words(&["cli.lang", "c"]), &env.layout),
            vec!["code="]
        );
        assert!(candidates(&words(&["cli.lang", "zh", ""]), &env.layout).is_empty());
        assert_eq!(
            candidates(&words(&["alias.check", "j"]), &env.layout),
            vec!["json"]
        );
        assert_eq!(
            candidates(&words(&["cli.hash.lock", ""]), &env.layout),
            vec!["reuse", "rebuild", "mode=", "yes="]
        );
        assert_eq!(
            candidates(&words(&["cli.hash.lock", "reuse", ""]), &env.layout),
            vec!["true", "false", "yes="]
        );
        assert_eq!(
            candidates(&words(&["cli.hash.lock", "reuse", "t"]), &env.layout),
            vec!["true"]
        );
        assert_eq!(
            candidates(&words(&["cli.proxy.github", ""]), &env.layout),
            vec!["direct", "ghproxy", "mode="]
        );
        assert_eq!(
            candidates(&words(&["cli.completion.script", ""]), &env.layout),
            vec!["zsh", "bash", "fish", "powershell", "pwsh", "shell="]
        );
        assert_eq!(
            candidates(&words(&["alias.domain.list", ""]), &env.layout),
            vec!["text", "json", "format="]
        );
        assert_eq!(
            candidates(
                &words(&["alias.domain.add", "proj", "~/p", ""]),
                &env.layout
            ),
            vec!["true", "false", "merge="]
        );
    }

    #[test]
    fn named_parameter_value_completion_keeps_full_token_and_respects_slots() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["cli.lang", "code=z"]), &env.layout),
            vec!["code=zh"]
        );
        assert_eq!(
            candidates(&words(&["cli.lang", "code="]), &env.layout),
            vec!["code=zh", "code=en", "code=auto"]
        );
        assert_eq!(
            candidates(&words(&["alias.check", "format=j"]), &env.layout),
            vec!["format=json"]
        );
        // 命名参数先占槽，位置 token 只填剩余槽位
        assert_eq!(
            candidates(&words(&["cli.hash.lock", "yes=true", ""]), &env.layout),
            vec!["reuse", "rebuild", "mode="]
        );
        assert!(candidates(&words(&["cli.hash.lock", "yes=true", "yes="]), &env.layout).is_empty());
        assert!(
            candidates(&words(&["cli.hash.lock", "reuse", "true", ""]), &env.layout).is_empty()
        );
    }

    #[test]
    fn named_parameter_names_are_completed_and_marked_no_space() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["alias.paths", ""]), &env.layout);
        assert_eq!(resolved.candidates, vec!["alias", "domain=", "format="]);
        assert!(resolved.no_space.contains("domain="));
        assert!(resolved.no_space.contains("format="));
        assert_eq!(
            candidates(&words(&["alias.paths", "a"]), &env.layout),
            vec!["alias"]
        );

        assert_eq!(
            candidates(&words(&["alias.paths", "d"]), &env.layout),
            vec!["domain="]
        );
        assert_eq!(
            candidates(&words(&["alias.paths", "f"]), &env.layout),
            vec!["format="]
        );
        assert_eq!(
            candidates(&words(&["alias.paths", "format="]), &env.layout),
            vec!["format=text", "format=json"]
        );
        assert_eq!(
            candidates(&words(&["alias.domain.add", ""]), &env.layout),
            vec!["name=", "path=", "merge="]
        );
        assert_eq!(
            candidates(&words(&["alias.domain.add", "proj", ""]), &env.layout),
            vec!["path=", "merge="]
        );
        // 含剩余参数的函数不补 name=
        assert!(
            !candidates(&words(&["alias.file", ""]), &env.layout)
                .iter()
                .any(|candidate| candidate.ends_with('='))
        );
    }

    #[test]
    fn domain_parameter_values_complete_existing_domains() {
        let mut env = TestEnv::new();
        env.layout
            .domains_mut()
            .insert("ops", std::path::PathBuf::from("/tmp/ops"), true);
        env.layout
            .domains_mut()
            .insert("proj", std::path::PathBuf::from("/tmp/proj"), false);

        assert_eq!(
            candidates(&words(&["alias.paths", ""]), &env.layout),
            vec!["alias", "ops", "proj", "domain=", "format="]
        );
        assert_eq!(
            candidates(&words(&["alias.paths", "o"]), &env.layout),
            vec!["ops"]
        );
        assert_eq!(
            candidates(&words(&["alias.paths", "domain=o"]), &env.layout),
            vec!["domain=ops"]
        );
        // domain.remove 排除默认域 alias
        assert_eq!(
            candidates(&words(&["alias.domain.remove", ""]), &env.layout),
            vec!["ops", "proj", "name="]
        );
        // domain.set 包含默认域 alias
        assert_eq!(
            candidates(&words(&["alias.domain.set", ""]), &env.layout),
            vec!["alias", "ops", "proj", "name=", "path=", "merge="]
        );
        assert_eq!(
            candidates(&words(&["alias.domain.set", "name=o"]), &env.layout),
            vec!["name=ops"]
        );
    }

    #[test]
    fn path_parameters_request_shell_file_fallback() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["cli.skill.install", ""]), &env.layout);
        assert!(resolved.files_fallback);
        assert_eq!(resolved.candidates, vec!["path=", "force="]);

        let resolved = resolve_completion(&words(&["cli.skill.install", "~/D"]), &env.layout);
        assert!(resolved.files_fallback);
        assert!(resolved.candidates.is_empty());

        let resolved = resolve_completion(&words(&["cli.skill.install", "dir", ""]), &env.layout);
        assert!(!resolved.files_fallback);
        assert_eq!(resolved.candidates, vec!["true", "false", "force="]);

        let resolved = resolve_completion(&words(&["alias.domain.add", "proj", ""]), &env.layout);
        assert!(resolved.files_fallback);
        assert_eq!(resolved.candidates, vec!["path=", "merge="]);

        let resolved = resolve_completion(&words(&["alias.domain.set", "proj", ""]), &env.layout);
        assert!(resolved.files_fallback);
        assert_eq!(resolved.candidates, vec!["path=", "merge="]);

        // 命名形式 `path=...` 暂不委派给 shell 文件补全
        let resolved = resolve_completion(&words(&["cli.skill.install", "path=x"]), &env.layout);
        assert!(!resolved.files_fallback);
        assert!(resolved.candidates.is_empty());
    }

    #[test]
    fn object_mode_has_no_candidates_for_object_or_unknown() {
        let env = TestEnv::new();
        assert!(candidates(&words(&["cli.skill", ""]), &env.layout).is_empty());
        assert!(candidates(&words(&["cli.help", ""]), &env.layout).is_empty());
        assert!(candidates(&words(&["cli.completion.candidates", ""]), &env.layout).is_empty());
        assert!(candidates(&words(&["nope.x", ""]), &env.layout).is_empty());
    }

    #[test]
    fn file_function_reuses_file_completion() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["alias.file", ""]), &env.layout),
            vec!["work@", "alias@"]
        );
        assert_eq!(
            candidates(&words(&["alias.file", "alias@ops", "i"]), &env.layout),
            vec!["init"]
        );
        assert_eq!(
            candidates(
                &words(&["cli.alias.file", "alias@ops", "json", "--n"]),
                &env.layout
            ),
            vec!["--no-check"]
        );
        let resolved = resolve_completion(&words(&["alias.file", "alias@ops", "i"]), &env.layout);
        assert!(resolved.descriptions.get("init").is_some());
    }

    #[test]
    fn run_function_completes_scope_and_scoped_keys() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({
                "build": "echo build",
                "deploy": {"--desc": "发布", "prod": "echo prod", "dev": "echo dev"}
            }),
        );

        assert_eq!(
            candidates(&words(&["alias.run", ""]), &env.layout),
            vec!["work@", "alias@"]
        );
        assert_eq!(
            candidates(&words(&["alias.run", "alias@release", ""]), &env.layout),
            vec!["build", "deploy"]
        );
        assert_eq!(
            candidates(
                &words(&["alias.run", "alias@release", "deploy", ""]),
                &env.layout
            ),
            vec!["dev", "prod"]
        );
        assert_eq!(
            candidates(
                &words(&["alias.run", "alias@release", "deploy", "p"]),
                &env.layout
            ),
            vec!["prod"]
        );
        assert!(
            candidates(
                &words(&["alias.run", "alias@release", "build", ""]),
                &env.layout
            )
            .is_empty()
        );
        let resolved = resolve_completion(&words(&["alias.run", "alias@release", ""]), &env.layout);
        assert_eq!(
            resolved.descriptions.get("deploy").map(String::as_str),
            Some("发布")
        );
    }

    #[test]
    fn legacy_resolve_completes_legacy_key() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"build": "echo build", "deploy": {"prod": "echo prod"}}),
        );

        let resolved = resolve_completion(&words(&["alias.legacyResolve", ""]), &env.layout);
        assert_eq!(resolved.candidates, vec!["work@", "alias@"]);
        assert!(resolved.no_space.contains("alias@"));
        assert_eq!(
            candidates(
                &words(&["alias.legacyResolve", "alias@release."]),
                &env.layout
            ),
            vec!["alias@release.build", "alias@release.deploy"]
        );
        assert_eq!(
            candidates(
                &words(&["alias.legacyResolve", "alias@release.deploy."]),
                &env.layout
            ),
            vec!["alias@release.deploy.prod"]
        );
    }

    #[test]
    fn main_and_resolve_delegate_to_top_level_completion() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"hello": "echo hi"}));

        assert!(
            candidates(&words(&["cli.main", "he"]), &env.layout).contains(&"hello".to_string())
        );
        assert!(
            candidates(&words(&["alias.resolve", "he"]), &env.layout)
                .contains(&"hello".to_string())
        );
        assert_eq!(
            candidates(&words(&["cli.main", "--v"]), &env.layout),
            vec!["--version"]
        );
        assert!(
            candidates(&words(&["cli.main", "cli.la"]), &env.layout)
                .contains(&"cli.lang".to_string())
        );
    }

    #[test]
    fn curl_function_delegates_to_curl_for_zsh() {
        assert_eq!(
            object::delegation_target(&words(&["cli.command.curl", "--"])),
            Some(words(&["curl"]))
        );
        assert_eq!(
            object::delegation_target(&words(&["cli.command.curl", "-I", ""])),
            Some(words(&["curl", "-I"]))
        );
        assert!(object::delegation_target(&words(&["alias.file", ""])).is_none());
    }

    #[test]
    fn shell_scripts_handle_no_space_marker() {
        assert!(ZSH.contains("\\x02"));
        assert!(ZSH.contains("-S ''"));
        assert!(POWERSHELL.contains("[char]2"));
    }

    #[test]
    fn generated_scripts_call_the_object_protocol() {
        for script in [ZSH, POWERSHELL] {
            assert!(script.contains("cli.completion.candidates"));
            assert!(!script.contains("-c completion"));
        }
    }

    #[test]
    fn zsh_script_requests_delegation() {
        assert!(ZSH.contains("--delegate"));
        assert!(ZSH.contains("_normal"));
        assert!(ZSH.contains("\\x01"));
    }

    #[test]
    fn zsh_script_guards_compdef() {
        // compdef 只在 compinit 之后才存在；没有就自己初始化，不能无条件调用
        assert!(ZSH.contains("$+functions[compdef]"));
        assert!(ZSH.contains("autoload -Uz compinit"));
    }

    #[test]
    fn generate_unsupported_shell_reports_an_error() {
        let error = generate("nushell").unwrap_err();
        assert!(error.contains("Unsupported shell: nushell"), "{error}");
        assert!(error.contains("zsh, bash, fish, powershell"), "{error}");
    }
}
