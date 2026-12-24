//! Shell 补全：生成 zsh / bash / fish / PowerShell 的注册脚本，并回答 `complete` 查询。

pub(crate) mod address;

use std::collections::HashMap;

use crate::builtin;
use crate::i18n::{tr, trf};
use crate::model::taps;
use crate::model::{Command, Description, MergedNode, Mode, PathLayout};
use crate::resolve;
use crate::utils::path::resolve_working_dir;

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
/// `with_descriptions` 为 true 时，内置选项和文件 key 在候选后追加 tab 分隔的
/// 描述；文件 key 的描述是别名文件路径，别名候选的描述是命令或分组摘要（与
/// 帮助里的别名列表一致）。
///
/// `delegate`（只有 zsh 传）：命中末尾透传叶子时输出目标命令词表，而不是候选。
pub fn complete(args: &[String], layout: &PathLayout, with_descriptions: bool, delegate: bool) {
    let mut args = args.to_vec();
    let mut resolved = resolve_completion(&args, layout);

    // 叶子没有子层，候选本来就为空；只在此时才做一次完整查找到叶子
    if resolved.candidates.is_empty()
        && let Some(target) = delegation_target(&args, layout)
    {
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

    let descriptions = if with_descriptions {
        let mut descriptions = dynamic_descriptions(&args, &resolved.candidates);
        descriptions.extend(resolved.descriptions);
        descriptions
    } else {
        HashMap::new()
    };

    for candidate in &resolved.candidates {
        println!(
            "{}",
            format_candidate(
                candidate,
                with_descriptions,
                descriptions.get(candidate).map(String::as_str),
            )
        );
    }
}

/// 补全结果：候选列表 + 别名候选的摘要描述。
struct ResolvedCompletion {
    candidates: Vec<String>,
    descriptions: HashMap<String, String>,
}

/// 动态描述：内置命令的候选给各自的说明。
///
/// 说明只能按「问的是哪个内置命令」来查：不同命令的候选词各不相同。
/// 命令只在 `-c` 之后出现，所以上下文从那里往后数。
fn dynamic_descriptions(args: &[String], candidates: &[String]) -> HashMap<String, String> {
    let mut descriptions = HashMap::new();

    if let Some(words) = command_words(args)
        && let Some(command) = words.first().and_then(|token| builtin::resolve_name(token))
    {
        for candidate in candidates {
            if let Some(description) = builtin::describe(command, candidate) {
                descriptions.insert(candidate.clone(), description.to_string());
            }
        }
    }

    descriptions
}

/// 内置选项的静态描述；动态候选不在这里。
fn describe_in(candidate: &str) -> Option<&'static str> {
    match candidate {
        "--help" | "-h" => Some(tr!("Print help", "打印帮助")),
        "--version" | "-V" => Some(tr!("Print version", "打印版本")),
        "--scope" => Some(tr!(
            "Run aliases from one tap or file only",
            "只在单个 tap 或文件里运行别名"
        )),
        "--only-resolve" => Some(tr!(
            "Print an alias's resolved JSON without running it",
            "把别名解析成 JSON 而不执行"
        )),
        "--list" | "-l" => Some(tr!(
            "List aliases in the merge space",
            "列出合并空间里的别名"
        )),
        "-c" => Some(tr!("Run a builtin command", "运行内置命令")),
        _ => builtin::describe_name(candidate),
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
/// 第一个词是别名时只在第一词位置补；`-c` 之后按那个内置命令自己的语法补。
fn resolve_completion(args: &[String], layout: &PathLayout) -> ResolvedCompletion {
    let Some((partial, prev)) = args.split_last() else {
        // 无参数：焦点在第一个词
        return top_level_completion("", layout);
    };

    if prev.is_empty() {
        return top_level_completion(partial, layout);
    }

    // 通用选项终止符之后，顶层以 `-` 开头的别名也进入正常候选。
    if prev.first().map(String::as_str) == Some("--") {
        return merged_top_level_completion(partial, layout);
    }

    // `--scope` 的值与它之后的路径都只在这一个文件里补；
    // `--scope <file> --only-resolve ...` 也是同一条路
    if prev.first().map(String::as_str) == Some("--scope") {
        if prev.get(2).map(String::as_str) == Some("--only-resolve") {
            let file_key = prev.get(1).map(String::as_str).unwrap_or_default();
            let rest = &prev[3..];
            if rest.first().map(String::as_str) == Some("--") {
                return scoped_path_completion(file_key, &[], partial, layout);
            }
            return scoped_path_completion(file_key, rest, partial, layout);
        }
        return scope_completion(prev, partial, layout);
    }

    // `--only-resolve` 之后的补全与直接调用别名一致
    if prev.first().map(String::as_str) == Some("--only-resolve") {
        return only_resolve_completion(&prev[1..], partial, layout);
    }

    // `-c` 之后：先补命令名，选定后按那个命令自己的语法补
    if command_words(prev).is_some() {
        return command_completion(prev, partial, layout);
    }

    if let Some((candidates, descriptions)) = merged_path_completion(prev, partial, layout) {
        return ResolvedCompletion {
            candidates,
            descriptions,
        };
    }
    ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
    }
}

/// `-c` 之后的词；第一词不是 `-c` 时返回 `None`。
fn command_words(args: &[String]) -> Option<&[String]> {
    match args.first().map(String::as_str) {
        Some("-c") => Some(&args[1..]),
        _ => None,
    }
}

/// `-c` 的补全：第一层是命令名，之后是那个命令自己的语法。
fn command_completion(prev: &[String], partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    let Some(words) = command_words(prev) else {
        return empty();
    };

    let Some(name) = words.first() else {
        return ResolvedCompletion {
            candidates: builtin::all()
                .iter()
                .map(|(name, _)| (*name).to_string())
                .filter(|name| name.starts_with(partial))
                .collect(),
            descriptions: HashMap::new(),
        };
    };

    match builtin::resolve_name(name)
        .and_then(|command| builtin_candidates(command, &words[1..], partial, layout))
    {
        Some(candidates) => ResolvedCompletion {
            candidates,
            descriptions: HashMap::new(),
        },
        None => empty(),
    }
}

/// 内置命令的候选由各命令自己定；没给出候选的名字返回 `None`，调用方按别名补。
fn builtin_candidates(
    command: &str,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> Option<Vec<String>> {
    match command {
        "check" => Some(builtin::check::complete(args, partial, layout)),
        "lang" => Some(builtin::lang::complete(args, partial)),
        "skill" => Some(builtin::skill::complete(args, partial, layout)),
        "completion" => Some(builtin::completion::complete(args, partial, layout)),
        "untap" => Some(builtin::untap::complete(args, partial, layout)),
        _ => None,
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

/// `--scope` 的补全：取值位补 tap 名与路径，之后只补这个目标里的 key。
fn scope_completion(prev: &[String], partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    let Some(file_key) = prev.get(1) else {
        return ResolvedCompletion {
            candidates: scope_value_candidates(partial, layout),
            descriptions: HashMap::new(),
        };
    };
    scoped_path_completion(file_key, &prev[2..], partial, layout)
}

/// `--scope` 取值位的候选：裸名字位置只补已注册的 tap 名，显式路径才补路径。
///
/// 裸名字只寻址 tap、不回退相对路径；当前目录的文件与目录只有写成 `./` 才出现。
fn scope_value_candidates(partial: &str, layout: &PathLayout) -> Vec<String> {
    if resolve::is_bare_scope_arg(partial) {
        return taps::load(&layout.config_path())
            .into_keys()
            .filter(|name| name.starts_with(partial))
            .collect();
    }
    address::complete_file_args(partial, layout)
}

/// 在指定文件里按空格路径补全别名 key。
fn scoped_path_completion(
    file_key: &str,
    path: &[String],
    partial: &str,
    layout: &PathLayout,
) -> ResolvedCompletion {
    let Ok(file) = resolve::load_scope_file(layout, file_key) else {
        return empty();
    };

    let mut current = &file.aliases;
    for part in path {
        match current.get(part) {
            Some(serde_json::Value::Object(inner)) => current = inner,
            _ => return empty(),
        }
    }

    let mut result = empty();
    for (key, value) in current {
        if crate::resolve::is_metadata_key(key) || !key.starts_with(partial) {
            continue;
        }
        result.candidates.push(key.clone());
        if let Some(description) = alias_summary(value) {
            result.descriptions.insert(key.clone(), description);
        }
    }
    result.candidates.sort();
    result
}

/// `--only-resolve` 之后的补全：可选 `--scope <file>`，其余按别名路径补。
fn only_resolve_completion(
    rest: &[String],
    partial: &str,
    layout: &PathLayout,
) -> ResolvedCompletion {
    match rest.first().map(String::as_str) {
        Some("--scope") => {
            let Some(file_key) = rest.get(1) else {
                return ResolvedCompletion {
                    candidates: scope_value_candidates(partial, layout),
                    descriptions: HashMap::new(),
                };
            };
            let path = if rest.get(2).map(String::as_str) == Some("--") {
                &[][..]
            } else {
                &rest[2..]
            };
            scoped_path_completion(file_key, path, partial, layout)
        }
        Some("--") => merged_top_level_completion(partial, layout),
        Some(_) => merged_completion(rest, partial, layout),
        None => {
            if partial.starts_with('-') {
                return ResolvedCompletion {
                    candidates: ["--scope"]
                        .into_iter()
                        .filter(|flag| flag.starts_with(partial))
                        .map(str::to_string)
                        .collect(),
                    descriptions: HashMap::new(),
                };
            }
            merged_completion(&[], partial, layout)
        }
    }
}

/// 按合并空间里的别名路径补全；路径不命中时返回空结果。
fn merged_completion(path: &[String], partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    match merged_path_completion(path, partial, layout) {
        Some((candidates, descriptions)) => ResolvedCompletion {
            candidates,
            descriptions,
        },
        None => empty(),
    }
}

/// 候选摘要：分组看 `--desc`，叶子看 `--cmd`；都没有就不给描述。
fn alias_summary(value: &serde_json::Value) -> Option<String> {
    if let Some(description) = value
        .as_object()
        .and_then(|object| object.get("--desc"))
        .and_then(Description::from_json)
        .and_then(|description| description.text().map(str::to_string))
    {
        return Some(description);
    }

    match value {
        serde_json::Value::String(command) => Some(command.clone()),
        serde_json::Value::Object(object) => object
            .get("--cmd")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        _ => None,
    }
}

fn empty() -> ResolvedCompletion {
    ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
    }
}

/// 末尾透传推断：返回目标词表（字面前缀 + 光标前参数）；其他占位符位置不固定，不委派。
fn delegation_target(args: &[String], layout: &PathLayout) -> Option<Vec<String>> {
    let (_, prev) = args.split_last()?;
    if prev.is_empty() {
        return None;
    }

    let (tokens, scoped) = if prev.first().map(String::as_str) == Some("--scope") {
        let file_key = prev.get(1)?;
        (prev.get(2..)?, Some(file_key.as_str()))
    } else {
        (prev, None)
    };
    // 第一词是 `-c` 时由 byk 自己补，不交给 shell
    if tokens.is_empty() || command_words(tokens).is_some() {
        return None;
    }

    let hit = match scoped {
        Some(file_key) => resolve::lookup_scoped(layout, file_key, tokens).ok()?,
        None => resolve::lookup(layout, tokens).ok()?,
    };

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

const GLOBAL_FLAGS: &[&str] = &[
    "--version",
    "-V",
    "--help",
    "-h",
    "--scope",
    "--only-resolve",
    "--list",
    "-l",
    "-c",
];

/// 顶层补全：全局开关与顶级别名（合并树 key）。内置命令只从 `-c` 之后补。
///
/// 文件地址只出现在 `--scope` 之后，不在第一词的位置。
fn top_level_completion(partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    if partial.starts_with('-') {
        return ResolvedCompletion {
            candidates: GLOBAL_FLAGS
                .iter()
                .filter(|f| f.starts_with(partial))
                .map(|f| f.to_string())
                .collect(),
            descriptions: HashMap::new(),
        };
    }

    merged_top_level_completion(partial, layout)
}

/// 补全顶级命令：只列合并树里的顶层 key，并附带节点摘要。
///
/// 只列合并树里的顶层可执行别名；文件地址由 `--scope` 的补全负责，不混进这张菜单。
fn merged_top_level_completion(partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    let merged = resolve::load_merged(layout);
    let mut result = ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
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
    local -a lines target items tilde_items
    local line value desc quoted tab=$'\t'

    lines=( ${(f)"$(byk -c completion candidates --delegate --with-descriptions -- "${(@)words[2,CURRENT]}" 2>/dev/null)"} )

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

    for line in "${lines[@]}"; do
        [[ -z ${line} ]] && continue
        value=${line%%${tab}*}
        if [[ ${value} == '~/'* ]]; then
            # compadd 会把开头的 `~` 转义成 `\~`；这里自行转义其余字符，保留 `~/`
            quoted=${(q)value}
            quoted="~${quoted:2}"
            tilde_items+=("${quoted}")
            continue
        fi
        if [[ ${line} == *${tab}* ]]; then
            desc=${line#*${tab}}
            items+=("${value//:/\\:}:${desc}")
        else
            items+=("${value}")
        fi
    done

    if (( ${#items} || ${#tilde_items} )); then
        if (( ${#items} )); then
            _describe 'byk' items
        fi
        if (( ${#tilde_items} )); then
            compadd -Q -- "${tilde_items[@]}"
        fi
    else
        # 没有候选就是没有：不置这个标记，comp 会接着拿当前目录的文件来补
        _comp_mesg=yes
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
    local i cur="" w glue=0
    local -a words
    # Git Bash 的 COMP_WORDBREAKS 含 @、: 等字符：含分隔符的词在 COMP_WORDS 里
    # 会被切开。纯分隔符拼回前一个词，紧跟其后的部分也接着拼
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
    COMPREPLY=($(compgen -W "$(byk -c completion candidates -- "${{words[@]}}" 2>/dev/null)" -- "$cur"))
    # readline 从最后一个词分隔符开始替换；候选里重复的前缀要摘掉，
    # 否则 `a:` + `a:b` 会变成 `a:a:b`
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
    byk -c completion candidates -- "$words" 2>/dev/null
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
            $arguments = @('-c', 'completion', 'candidates', '--with-descriptions')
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
        foreach ($line in $lines) {
            if (-not $line) { continue }
            $pair = $line -split "`t", 2
            $tooltip = if ($pair.Count -gt 1) { $pair[1] } else { $pair[0] }
            [System.Management.Automation.CompletionResult]::new($pair[0], $pair[0], 'ParameterValue', $tooltip)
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
    use crate::model::taps;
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
            let root_dir = temp.path().to_path_buf();
            let work_dir = temp.path().to_path_buf();

            let layout = PathLayout::from_dirs(root_dir, work_dir);

            TestEnv {
                _temp: temp,
                layout,
            }
        }

        /// 在当前目录中创建一个 .byk.json 文件并注册为同名 tap。
        ///
        /// 合并空间只装 tap：写入的文件自动进注册表，空 stem（匿名文件）除外。
        fn add_alias_file(&self, stem: &str, content: &serde_json::Value) {
            let path = self.layout.work_dir().join(format!("{}.byk.json", stem));
            fs::write(&path, serde_json::to_string_pretty(content).unwrap()).unwrap();
            if !stem.is_empty() {
                taps::set(&self.layout.config_path(), stem, &path).unwrap();
            }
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
        // 文件 key 属于 `--scope` 的地址语法，只在 @ 前缀下出现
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

        // 第一词不再有命令：内置命令只从 `-c` 之后补
        for name in ["add", "print", "remove"] {
            assert!(!completions.contains(&name.to_string()), "{name}");
        }
        // 文件地址不是第一词：它只跟在 `--scope` 后面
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
    fn scope_is_described_like_help() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["--sc"]), &env.layout);

        assert_eq!(resolved.candidates, vec!["--scope".to_string()]);
        assert_eq!(
            describe_in("--scope"),
            Some("Run aliases from one tap or file only")
        );
    }

    #[test]
    fn command_option_completes_builtin_names() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["-c", ""]), &env.layout);

        assert!(resolved.candidates.contains(&"completion".to_string()));
        assert!(resolved.candidates.contains(&"skill".to_string()));
        assert!(!resolved.candidates.contains(&"add".to_string()));
        assert_eq!(describe_in("-c"), Some("Run a builtin command"));
    }

    #[test]
    fn command_option_has_no_second_layer_for_a_disabled_builtin() {
        let env = TestEnv::new();
        assert!(candidates(&words(&["-c", "add", ""]), &env.layout).is_empty());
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
    fn prefix_completes_file_paths_only_with_explicit_path() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("debug", &json!({"build": "echo build"}));
        let completions = address::complete_file_args("./r", &env.layout);
        assert_eq!(completions, vec!["./release.byk.json".to_string()]);
        assert!(address::complete_file_args("r", &env.layout).is_empty());
    }

    #[test]
    fn file_paths_are_sorted_and_include_anonymous_and_directories() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("debug", &json!({"build": "echo build"}));
        env.add_alias_file("", &json!({"anon": "echo anon"}));
        fs::write(env.layout.work_dir().join("notes.txt"), "not an alias file").unwrap();
        fs::create_dir(env.layout.work_dir().join("www")).unwrap();
        fs::create_dir(env.layout.work_dir().join("www").join("nested")).unwrap();
        fs::write(env.layout.work_dir().join("www").join("ops.byk.json"), "{}").unwrap();
        assert_eq!(
            address::complete_file_args("./", &env.layout),
            vec![
                "./.byk.json".to_string(),
                "./cli/".to_string(),
                "./debug.byk.json".to_string(),
                "./release.byk.json".to_string(),
                "./www/".to_string(),
            ]
        );
        assert!(address::complete_file_args("", &env.layout).is_empty());
        assert_eq!(
            address::complete_file_args("www/", &env.layout),
            vec!["www/nested/".to_string(), "www/ops.byk.json".to_string()]
        );
    }

    #[test]
    fn unknown_file_prefix_returns_empty() {
        let env = TestEnv::new();
        assert!(address::complete_file_args("./nope", &env.layout).is_empty());
    }

    #[test]
    fn tilde_completes_home_entries() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir(home.join("repo")).unwrap();
        fs::write(home.join("demo.byk.json"), "{}").unwrap();
        let layout = PathLayout::from_dirs(home.join(".byk"), home.clone());

        assert_eq!(address::complete_file_args("~", &layout), vec!["~/"]);
        assert_eq!(
            address::complete_file_args("~/", &layout),
            vec!["~/demo.byk.json".to_string(), "~/repo/".to_string()]
        );
        assert_eq!(
            address::complete_file_args("~/r", &layout),
            vec!["~/repo/".to_string()]
        );
    }

    #[test]
    fn scope_value_completes_registered_taps_only() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("ops", &json!({"build": "echo build"}));
        fs::write(env.layout.work_dir().join("local.byk.json"), "{}").unwrap();
        fs::create_dir(env.layout.work_dir().join("pkg")).unwrap();

        assert_eq!(
            candidates(&words(&["--scope", ""]), &env.layout),
            vec!["ops".to_string(), "release".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--scope", "r"]), &env.layout),
            vec!["release".to_string()]
        );
        // 未注册的本地文件与目录在裸名字位置不出现
        assert!(candidates(&words(&["--scope", "l"]), &env.layout).is_empty());
        assert!(candidates(&words(&["--scope", "p"]), &env.layout).is_empty());
    }

    #[test]
    fn scope_value_completes_paths_only_with_explicit_path() {
        let env = TestEnv::new();
        fs::write(env.layout.work_dir().join("local.byk.json"), "{}").unwrap();
        fs::create_dir(env.layout.work_dir().join("pkg")).unwrap();
        fs::write(env.layout.work_dir().join("pkg").join("ops.byk.json"), "{}").unwrap();

        assert_eq!(
            candidates(&words(&["--scope", "./"]), &env.layout),
            vec!["./local.byk.json".to_string(), "./pkg/".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--scope", "./l"]), &env.layout),
            vec!["./local.byk.json".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--scope", "./pkg/"]), &env.layout),
            vec!["./pkg/ops.byk.json".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--scope", "."]), &env.layout),
            vec!["./".to_string()]
        );
        // 裸名字位置不列当前目录的路径
        assert!(candidates(&words(&["--scope", "local"]), &env.layout).is_empty());
        assert_eq!(
            candidates(&words(&["--scope", "pkg/"]), &env.layout),
            vec!["pkg/ops.byk.json".to_string()]
        );
    }

    #[test]
    fn scope_completes_keys_of_that_file_only() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        env.add_alias_file("other", &json!({"nothing": "echo nothing"}));

        assert_eq!(
            candidates(&words(&["--scope", "release", ""]), &env.layout),
            vec!["build".to_string(), "deploy".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--scope", "release", "bu"]), &env.layout),
            vec!["build".to_string()]
        );
    }

    #[test]
    fn scope_descends_into_groups() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": {"prod": "echo prod", "dev": "echo dev"}}),
        );

        assert_eq!(
            candidates(&words(&["--scope", "release", "deploy", ""]), &env.layout),
            vec!["dev".to_string(), "prod".to_string()]
        );
    }

    #[test]
    fn scope_stops_at_a_leaf() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));

        // 叶子没有子层：后面不该冒出别的文件的 key
        assert!(candidates(&words(&["--scope", "release", "deploy", ""]), &env.layout).is_empty());
    }

    #[test]
    fn only_resolve_completes_merged_aliases() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({"build": "echo build", "deploy": {"prod": "echo prod"}}),
        );

        assert_eq!(
            candidates(&words(&["--only-resolve", "b"]), &env.layout),
            vec!["build".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--only-resolve", "deploy", ""]), &env.layout),
            vec!["prod".to_string()]
        );
        // 刚打完选项、空格之后：补 `--scope` 与合并空间别名
        let resolved = resolve_completion(&words(&["--only-resolve", "--s"]), &env.layout);
        assert_eq!(resolved.candidates, vec!["--scope".to_string()]);
    }

    #[test]
    fn only_resolve_completes_scoped_keys_in_either_order() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        env.add_alias_file("other", &json!({"nothing": "echo nothing"}));

        assert_eq!(
            candidates(
                &words(&["--only-resolve", "--scope", "release", ""]),
                &env.layout
            ),
            vec!["build".to_string(), "deploy".to_string()]
        );
        assert_eq!(
            candidates(
                &words(&["--scope", "release", "--only-resolve", ""]),
                &env.layout
            ),
            vec!["build".to_string(), "deploy".to_string()]
        );
        assert_eq!(
            candidates(
                &words(&["--scope", "release", "--only-resolve", "b"]),
                &env.layout
            ),
            vec!["build".to_string()]
        );
        assert_eq!(
            candidates(&words(&["--only-resolve", "--scope", ""]), &env.layout),
            vec!["other".to_string(), "release".to_string()]
        );
    }

    #[test]
    fn a_builtin_name_is_an_alias_name_at_the_first_word() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"config": "echo mine"}));

        // 名字自由了：磁盘上有就叫这个名字，同名的命令不再把它挤掉
        assert_eq!(
            get_completions("co", &env.layout),
            vec!["config".to_string()]
        );
    }

    #[test]
    fn top_level_has_no_file_addresses() {
        // 文件地址只出现在 `--scope` 之后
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
    ///
    /// 第一词是命令名时自动补上 `-c`：内置命令只从那儿进入，各用例照写它自己的语法。
    fn words(list: &[&str]) -> Vec<String> {
        let mut args = Vec::new();
        if list
            .first()
            .and_then(|word| builtin::parse_name(word))
            .is_some()
        {
            args.push("-c".to_string());
        }
        args.extend(list.iter().map(|s| s.to_string()));
        args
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
        assert!(!result.contains(&"config".to_string()));
    }

    #[test]
    fn get_completions_offer_only_live_global_flags() {
        let env = TestEnv::new();
        assert_eq!(
            get_completions("--s", &env.layout),
            vec!["--scope".to_string()]
        );
        assert_eq!(
            get_completions("--l", &env.layout),
            vec!["--list".to_string()]
        );
        assert_eq!(get_completions("-l", &env.layout), vec!["-l".to_string()]);
        // `--paths` / `--check` 移到了 `byk -c` 的内置命令下：第一词位置不再有它们
        assert!(get_completions("--p", &env.layout).is_empty());
        // `--command` 撤了，只剩 `-c`：两个前缀都不该冒出候选
        assert!(get_completions("--c", &env.layout).is_empty());
        assert!(get_completions("--co", &env.layout).is_empty());
    }

    #[test]
    fn a_file_key_is_not_a_first_word() {
        // 文件 key 只能出现在 `--scope` 之后：第一词位置没有候选
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        assert!(get_completions("release", &env.layout).is_empty());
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
    fn builtin_options_have_descriptions() {
        for flag in GLOBAL_FLAGS {
            assert!(describe_in(flag).is_some(), "{flag}");
        }
    }

    #[test]
    fn builtin_command_names_carry_descriptions() {
        assert_eq!(
            describe_in("lang"),
            Some("show or set the interface language")
        );
        assert_eq!(describe_in("config"), None);
        assert_eq!(
            describe_in("--list"),
            Some("List aliases in the merge space")
        );
        assert_eq!(describe_in("-l"), Some("List aliases in the merge space"));
    }

    #[test]
    fn candidates_builtin_untap_completes_registered_taps() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("ops", &json!({"build": "echo build"}));
        fs::write(env.layout.work_dir().join("local.byk.json"), "{}").unwrap();

        assert_eq!(
            candidates(&words(&["untap", ""]), &env.layout),
            vec!["ops".to_string(), "release".to_string()]
        );
        assert_eq!(
            candidates(&words(&["untap", "r"]), &env.layout),
            vec!["release".to_string()]
        );
        assert!(candidates(&words(&["untap", "l"]), &env.layout).is_empty());
        assert!(candidates(&words(&["untap", "ops", ""]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_builtin_lang_values() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["lang", ""]), &env.layout),
            vec!["auto".to_string(), "en".to_string(), "zh".to_string()]
        );
        assert_eq!(
            candidates(&words(&["lang", "e"]), &env.layout),
            vec!["en".to_string()]
        );
    }

    #[test]
    fn builtin_descriptions_follow_the_addressed_command() {
        let lang = dynamic_descriptions(&words(&["lang", ""]), &["auto".to_string()]);
        assert_eq!(
            lang.get("auto").map(String::as_str),
            Some("Follow the system locale (default)")
        );
    }

    #[test]
    fn builtin_descriptions_cover_lang_values() {
        let map = dynamic_descriptions(&words(&["lang", ""]), &["zh".to_string()]);
        assert_eq!(map.get("zh").map(String::as_str), Some("Chinese"));
    }

    #[test]
    fn format_candidate_plain_and_described() {
        assert_eq!(format_candidate("--help", false, None), "--help");
        assert_eq!(format_candidate("--help", true, None), "--help\tPrint help");
        assert_eq!(format_candidate("build", true, None), "build");
        assert_eq!(format_candidate("init", true, None), "init");
        assert_eq!(
            format_candidate("--scope", true, None),
            "--scope\tRun aliases from one tap or file only"
        );
        assert_eq!(
            format_candidate("release", true, Some("release.byk.json")),
            "release\trelease.byk.json"
        );
        assert_eq!(
            format_candidate("release", false, Some("ignored")),
            "release"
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
    fn delegate_to_byk_resolves_inside() {
        // `byk csh <TAB>` 等同 `byk -c completion <TAB>`：byk 的命令行只能原地补
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"csh": "byk -c completion ${...args}"}));

        let args = words(&["csh", ""]);
        let target = delegation_target(&args, &env.layout).expect("target");
        assert_eq!(target, words(&["byk", "-c", "completion"]));
        let inner = byk_target_words(&target, &args).expect("inner words");
        assert_eq!(inner, words(&["-c", "completion", ""]));
        assert_eq!(
            candidates(&inner, &env.layout),
            vec![
                "install".to_string(),
                "uninstall".to_string(),
                "zsh".to_string(),
                "bash".to_string(),
                "fish".to_string(),
                "powershell".to_string(),
            ]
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
    fn delegate_skips_groups_unknowns_and_scope_without_key() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"grp": {"sub": "echo hi"}}));

        assert_eq!(delegation_target(&words(&["grp", ""]), &env.layout), None);
        assert_eq!(delegation_target(&words(&["nope", ""]), &env.layout), None);
        assert_eq!(
            delegation_target(&words(&["--scope", "tools"]), &env.layout),
            None
        );
    }

    #[test]
    fn delegate_works_with_scope() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"hello": "git branch ${args}"}));

        assert_eq!(
            delegation_target(&words(&["--scope", "tools", "hello", ""]), &env.layout),
            Some(words(&["git", "branch"]))
        );
    }

    #[test]
    fn zsh_script_requests_delegation() {
        assert!(ZSH.contains("--delegate"));
        assert!(ZSH.contains("_normal"));
        assert!(ZSH.contains("\\x01"));
    }

    #[test]
    fn zsh_script_keeps_tilde_unquoted() {
        assert!(ZSH.contains("tilde_items"));
        assert!(ZSH.contains("compadd -Q -- \"${tilde_items[@]}\""));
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
