//! Shell 补全：生成 zsh / bash / fish / PowerShell 的注册脚本，并回答 `complete` 查询。

pub(crate) mod address;

use std::collections::HashMap;

use crate::builtin;
use crate::file;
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
/// `with_descriptions` 为 true 时，内置选项、文件方法与文件 key 在候选后
/// 追加 tab 分隔的描述；文件 key 的描述是别名文件路径，别名候选的描述是命令或
/// 分组摘要（与帮助里的别名列表一致）。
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

    // 文件对象方法的选项与别处的开关可能同名：先按文件方法自己的说明补。
    let prefer_file_option = args.first().is_some_and(|first| {
        first.contains('@') && crate::model::domain::split_method(first).1.is_some()
    }) && args.last().is_some_and(|partial| partial.starts_with('-'));

    // 全有或全无：任意候选缺摘要就整组不带摘要。zsh 的 `_describe` 会把有摘要
    // 和没摘要的条目分成两段渲染，混着出现排版会很割裂。
    let (descriptions, show_descriptions) = if with_descriptions {
        let mut descriptions = dynamic_descriptions(&args, &resolved.candidates, layout);
        descriptions.extend(resolved.descriptions);
        descriptions.retain(|_, description| !description.is_empty());
        match uniform_descriptions(&resolved.candidates, descriptions, prefer_file_option) {
            Some(descriptions) => (descriptions, true),
            None => (HashMap::new(), false),
        }
    } else {
        (HashMap::new(), false)
    };

    for candidate in &resolved.candidates {
        println!(
            "{}",
            format_candidate(
                candidate,
                show_descriptions,
                prefer_file_option,
                descriptions.get(candidate).map(String::as_str),
            )
        );
    }
}

/// 全有或全无地保留摘要：每条候选都必须有非空摘要（动态描述或静态说明），
/// 否则整组返回 `None`，由调用方不带摘要输出。
fn uniform_descriptions(
    candidates: &[String],
    descriptions: HashMap<String, String>,
    prefer_file_option: bool,
) -> Option<HashMap<String, String>> {
    let complete = candidates.iter().all(|candidate| {
        descriptions
            .get(candidate)
            .is_some_and(|description| !description.is_empty())
            || describe_in(candidate, prefer_file_option)
                .is_some_and(|description| !description.is_empty())
    });
    complete.then_some(descriptions)
}

/// 补全结果：候选列表 + 别名候选的摘要描述。
struct ResolvedCompletion {
    candidates: Vec<String>,
    descriptions: HashMap<String, String>,
}

/// 动态描述：文件 key 给别名文件路径，内置命令的候选给各自的说明。
///
/// 说明只能按「问的是哪个目标」来查：`.config` 与 `work@ops` 都有 `set`，
/// 前者改设置、后者改别名。命令只在首词以 `.` 开头时出现，上下文从那里数。
fn dynamic_descriptions(
    args: &[String],
    candidates: &[String],
    layout: &PathLayout,
) -> HashMap<String, String> {
    let mut descriptions = file_key_descriptions(candidates, layout);

    if let Some(command) = args
        .first()
        .and_then(|first| first.strip_prefix('.'))
        .and_then(builtin::resolve_name)
    {
        for candidate in candidates {
            if let Some(description) = builtin::describe(command, candidate) {
                descriptions.insert(candidate.clone(), description.to_string());
            }
        }
    }

    descriptions
}

/// 文件 key → 展示用别名文件路径。
///
/// 文件 key 不含点号（`validate_filename` 拒绝带点号的 stem）。候选可能用了缩写
/// 前缀（`wor@`），这里还原成完整 key 再查文件路径，描述挂回候选本身。
fn file_key_descriptions(candidates: &[String], layout: &PathLayout) -> HashMap<String, String> {
    let scoped: Vec<(crate::model::Scope, &str, &String)> = candidates
        .iter()
        .filter_map(|candidate| {
            let (scope, rest) = crate::model::domain::parse(candidate)?;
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

/// 内置选项的静态描述；动态候选不在这里。
fn describe_in(candidate: &str, prefer_file_option: bool) -> Option<&'static str> {
    match candidate {
        "--help" | "-h" => Some(tr!("Print help", "打印帮助")),
        "--version" | "-V" => Some(tr!("Print version", "打印版本")),
        _ if prefer_file_option => file::describe_option(candidate),
        _ => candidate.strip_prefix('.').and_then(builtin::describe_name),
    }
}

fn format_candidate(
    candidate: &str,
    with_descriptions: bool,
    prefer_file_option: bool,
    dynamic_description: Option<&str>,
) -> String {
    if !with_descriptions {
        return candidate.to_string();
    }

    match dynamic_description.or_else(|| describe_in(candidate, prefer_file_option)) {
        Some(description) => format!("{}\t{}", candidate, description),
        None => candidate.to_string(),
    }
}

/// 解析补全：产出候选与别名摘要描述，合并树只加载一次。
///
/// 第一个词是别名时只在第一词位置补；首词是 `.command` 时按那个内置命令
/// 自己的语法补。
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

    // 首词是文件地址：带点走文件对象方法，不带点只补这个文件里的 key
    if let Some(first) = prev.first().filter(|word| word.contains('@')) {
        return address_completion(first, &prev[1..], partial, layout);
    }

    // 首词以 `.` 开头：已选定的内置命令，按它自己的语法补参数
    if let Some(first) = prev.first().filter(|word| word.starts_with('.')) {
        if builtin::resolve_name(&first[1..]) == Some("preview") {
            // `.preview` 的参数与 `byk <args>` 相同：补全也直接交给主语法。
            let mut rewritten = prev[1..].to_vec();
            rewritten.push(partial.to_string());
            return resolve_completion(&rewritten, layout);
        }
        return command_completion(first, &prev[1..], partial, layout);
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

/// `.command` 之后的补全：按那个内置命令自己的语法补参数。
fn command_completion(
    first: &str,
    args: &[String],
    partial: &str,
    layout: &PathLayout,
) -> ResolvedCompletion {
    let Some(command) = builtin::resolve_name(&first[1..]) else {
        return empty();
    };

    let candidates = match builtin_candidates(command, args, partial, layout) {
        Some(candidates) => candidates,
        None => return empty(),
    };
    ResolvedCompletion {
        candidates,
        descriptions: HashMap::new(),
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
        "check" => Some(builtin::check::complete(args, partial)),
        "config" => Some(builtin::config::complete(args, partial)),
        "curl" => Some(builtin::curl::complete(args, partial)),
        "hash" => Some(builtin::hash::complete(args, partial)),
        "help" => Some(builtin::help::complete(args, partial)),
        "list" => Some(builtin::list::complete(args, partial)),
        "paths" => Some(builtin::paths::complete(args, partial)),
        "skill" => Some(builtin::skill::complete(args, partial, layout)),
        "completion" => Some(builtin::completion::complete(args, partial, layout)),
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

/// 首词是文件地址时的补全：带方法走文件方法语法，否则只补这个文件里的 key。
fn address_completion(
    first: &str,
    rest: &[String],
    partial: &str,
    layout: &PathLayout,
) -> ResolvedCompletion {
    let (file, method) = crate::model::domain::split_method(first);
    let Some((scope, stem)) = crate::model::domain::parse(file) else {
        return empty();
    };
    let Some(method) = method else {
        return file_completion(first, rest, partial, layout);
    };

    ResolvedCompletion {
        candidates: file::complete::complete_args(&scope, stem, method, rest, partial, layout),
        descriptions: HashMap::new(),
    }
}

/// 文件地址之后的补全：之后只补这个文件里的 key。
fn file_completion(
    file_key: &str,
    rest: &[String],
    partial: &str,
    layout: &PathLayout,
) -> ResolvedCompletion {
    let Ok(file) = resolve::load_scope_file(layout, file_key) else {
        return empty();
    };

    let mut inherited_cwd = file.inherited_cwd.clone();
    let mut current = &file.aliases;
    for part in rest {
        inherited_cwd = effective_group_cwd(current, inherited_cwd);
        match current.get(part) {
            Some(serde_json::Value::Object(inner)) => current = inner,
            _ => return empty(),
        }
    }
    let inherited_cwd = effective_group_cwd(current, inherited_cwd);

    let mut result = empty();
    for (key, value) in current {
        if crate::resolve::is_metadata_key(key) || !key.starts_with(partial) {
            continue;
        }
        result.candidates.push(key.clone());
        if let Some(summary) =
            resolve::value_summary(value, inherited_cwd.as_deref(), Some(&file.path))
        {
            result.descriptions.insert(key.clone(), summary.line());
        }
    }
    result.candidates.sort();
    result
}

/// 当前分组生效的 `--cwd`：分组自己写了就覆盖继承值。
fn effective_group_cwd(
    object: &serde_json::Map<String, serde_json::Value>,
    inherited: Option<String>,
) -> Option<String> {
    object
        .get("--cwd")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .or(inherited)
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

    // 首词以 `.` 开头是内置命令，由 byk 自己补，不交给 shell
    if prev.first().is_some_and(|first| first.starts_with('.')) {
        return None;
    }

    let (tokens, scoped) = match prev.first() {
        Some(first) if first.contains('@') => {
            let (file, method) = crate::model::domain::split_method(first);
            // 文件对象方法不是别名查找，没有可委派的目标
            if method.is_some() {
                return None;
            }
            (prev.get(1..)?, Some(file))
        }
        _ => (prev, None),
    };
    if tokens.is_empty() {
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

    let mut target = match &hit.resolved.definition.command {
        Command::Shell(command) => passthrough_prefix(command)?,
        // 直接执行数组末尾的 `@${args}` / `@${...args}` 把参数逐个展开成 argv
        Command::Exec(argv) => exec_passthrough_prefix(argv)?,
        Command::Sequence(_) => return None,
    };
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

/// 直接执行数组末尾是独立的 `@${args}` / `@${...args}` 时，返回它前面的字面 argv。
fn exec_passthrough_prefix(argv: &[String]) -> Option<Vec<String>> {
    let (last, prefix) = argv.split_last()?;
    if !matches!(last.as_str(), "@${args}" | "@${...args}") {
        return None;
    }
    if prefix.is_empty() || !prefix.iter().all(|word| is_literal_command_word(word)) {
        return None;
    }
    Some(prefix.to_vec())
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

/// 顶层补全：全局开关、合并空间别名（合并树 key）与以 `.` 开头的内置命令。
/// 文件地址只在已经敲了 `@` 之后补该域里的文件名，没有 `@` 时不补域本身。
/// 空输入不列内置命令——它们是隐藏的，敲了 `.` 才出。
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

    if let Some(prefix) = partial.strip_prefix('.') {
        return ResolvedCompletion {
            candidates: builtin::all()
                .iter()
                .filter(|(name, _)| name.starts_with(prefix))
                .map(|(name, _)| format!(".{name}"))
                .collect(),
            descriptions: HashMap::new(),
        };
    }

    let mut result = merged_top_level_completion(partial, layout);
    result
        .candidates
        .extend(address::complete_address(partial, layout));

    // `alias@ops.` 之后补方法：候选是完整首词，描述取方法自己的说明
    for candidate in address::complete_methods(partial, layout) {
        if let Some((_, verb)) = candidate.rsplit_once('.')
            && let Some(description) = file::spec::describe_verb(verb)
        {
            result
                .descriptions
                .insert(candidate.clone(), description.to_string());
        }
        result.candidates.push(candidate);
    }
    result
}

/// 补全顶级命令：只列合并树里的顶层 key，并附带节点摘要。
///
/// 只列合并树里的顶层可执行别名；文件地址只在敲了 `@` 后由 [`top_level_completion`] 追加。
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
    local -a lines target items
    local line value desc tab=$'\t'

    lines=( ${(f)"$(byk .completion candidates --delegate --with-descriptions -- "${(@)words[2,CURRENT]}" 2>/dev/null)"} )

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
        if [[ ${line} == *${tab}* ]]; then
            desc=${line#*${tab}}
            items+=("${value//:/\\:}:${desc}")
        else
            items+=("${value}")
        fi
    done

    if (( ${#items} )); then
        _describe 'byk' items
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
    COMPREPLY=($(compgen -W "$(byk .completion candidates -- "${{words[@]}}" 2>/dev/null)" -- "$cur"))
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
    byk .completion candidates -- "$words" 2>/dev/null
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
            $arguments = @('.completion', 'candidates', '--with-descriptions')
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
    fn merged_top_level_excludes_file_addresses() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        let completions = get_top_level_completions("", &env.layout);
        // 合并树只列别名；文件地址由 top_level_completion 单独追加
        assert!(!completions.iter().any(|c| c.contains('@')));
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
    fn top_level_offers_aliases_without_domains() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"hello": "echo hi"}));
        let completions = get_completions("", &env.layout);

        assert!(completions.contains(&"hello".to_string()));
        // 没有 @ 不补域：work@ / alias@ 只在敲了 @ 后补文件
        assert!(!completions.contains(&"work@".to_string()));
        assert!(!completions.contains(&"alias@".to_string()));
        // 内置命令以 `.` 开头，空输入不列：它们是隐藏的
        for name in ["add", "file", "print", "remove"] {
            assert!(!completions.contains(&name.to_string()), "{name}");
        }
        assert!(!completions.iter().any(|c| c.starts_with('.')));
    }

    #[test]
    fn top_level_filters_by_prefix() {
        let env = TestEnv::new();

        assert!(get_completions("fi", &env.layout).is_empty());
        // 前缀不补域名
        assert!(get_completions("wor", &env.layout).is_empty());
    }

    #[test]
    fn aliases_complete_by_prefix() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"workspace": "echo ws"}));

        assert_eq!(
            get_completions("work", &env.layout),
            vec!["workspace".to_string()]
        );
    }

    #[test]
    fn scope_option_is_not_offered() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["--sc"]), &env.layout);

        assert!(resolved.candidates.is_empty());
        assert_eq!(describe_in("--scope", false), None);
    }

    #[test]
    fn dot_completes_builtin_names() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&["."]), &env.layout);

        assert!(resolved.candidates.contains(&".hash".to_string()));
        assert!(resolved.candidates.contains(&".completion".to_string()));
        assert!(resolved.candidates.contains(&".help".to_string()));
        assert!(!resolved.candidates.contains(&"add".to_string()));
        // `file` 撤了：文件操作走 `alias@ops.<method>`，不在命令表里
        assert!(!resolved.candidates.contains(&".file".to_string()));
        // 空输入不列内置命令：它们是隐藏的
        assert!(
            !get_completions("", &env.layout)
                .iter()
                .any(|c| c.starts_with('.'))
        );
        assert_eq!(
            describe_in(".check", false),
            Some("check alias files for problems")
        );
        assert_eq!(describe_in("check", false), None);
    }

    #[test]
    fn dot_command_hands_the_rest_to_the_named_builtin() {
        let env = TestEnv::new();
        let completions = candidates(&words(&["config", ""]), &env.layout);

        // `.config` 之后是它自己的语法，不回到别名查找
        assert!(!completions.is_empty());
        for name in [".config", ".completion"] {
            assert!(!completions.contains(&name.to_string()), "{name}");
        }
    }

    #[test]
    fn dot_completes_builtin_names_by_prefix() {
        let env = TestEnv::new();
        let completions = candidates(&[".pr".to_string()], &env.layout);

        assert_eq!(completions, vec![".preview".to_string()]);
    }

    #[test]
    fn dot_command_hands_the_rest_to_a_uniquely_prefixed_builtin() {
        let env = TestEnv::new();
        let completions = candidates(&[".con".to_string(), String::new()], &env.layout);

        // `.con` 唯一前缀命中 `.config`，之后照常补它自己的语法
        assert!(!completions.is_empty());
    }

    #[test]
    fn removed_file_builtin_has_no_candidates() {
        let env = TestEnv::new();
        assert!(candidates(&words(&[".file", ""]), &env.layout).is_empty());
        assert!(candidates(&words(&[".f", ""]), &env.layout).is_empty());
    }

    #[test]
    fn dot_command_has_no_second_layer_for_an_unknown_command() {
        let env = TestEnv::new();
        assert!(candidates(&words(&[".add", ""]), &env.layout).is_empty());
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
    fn at_prefix_completes_file_keys() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("debug", &json!({"build": "echo build"}));
        // alias_dir 中是默认域文件，key 为 alias@ 前缀
        let completions = address::complete_file_names("alias@r", &env.layout);
        assert_eq!(completions, vec!["alias@release".to_string()]);
    }

    #[test]
    fn at_prefix_file_keys_are_sorted() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("debug", &json!({"build": "echo build"}));
        assert_eq!(
            address::complete_file_names("alias@", &env.layout),
            vec!["alias@debug".to_string(), "alias@release".to_string()]
        );
    }

    #[test]
    fn at_prefix_unknown_file_returns_empty() {
        let env = TestEnv::new();
        assert!(address::complete_file_names("alias@nope", &env.layout).is_empty());
    }

    #[test]
    fn first_word_completes_file_addresses() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));

        let top = candidates(&words(&[""]), &env.layout);
        assert!(!top.contains(&"work@".to_string()));
        assert!(!top.contains(&"alias@".to_string()));
        assert_eq!(
            candidates(&words(&["alias@r"]), &env.layout),
            vec!["alias@release".to_string()]
        );
    }

    #[test]
    fn address_completes_keys_of_that_file_only() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        env.add_alias_file("other", &json!({"nothing": "echo nothing"}));

        assert_eq!(
            candidates(&words(&["alias@release", ""]), &env.layout),
            vec!["build".to_string(), "deploy".to_string()]
        );
        assert_eq!(
            candidates(&words(&["alias@release", "bu"]), &env.layout),
            vec!["build".to_string()]
        );
    }

    #[test]
    fn address_completion_describes_groups_and_leaves() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({
                "build": "echo build",
                "deploy": {
                    "prod": "echo prod",
                    "staging": "echo staging",
                    "nested": {"x": "echo x"}
                },
                "发布": {"--desc": "发布流程", "web": "echo web"}
            }),
        );

        let resolved = resolve_completion(&words(&["alias@release", ""]), &env.layout);
        assert_eq!(
            resolved.descriptions.get("build").map(String::as_str),
            Some("echo build")
        );
        // 分组没有 --desc 也要有摘要；计数只算直接子别名
        assert_eq!(
            resolved.descriptions.get("deploy").map(String::as_str),
            Some("Alias group #2")
        );
        assert_eq!(
            resolved.descriptions.get("发布").map(String::as_str),
            Some("发布流程 #1")
        );
    }

    #[test]
    fn address_descends_into_groups() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": {"prod": "echo prod", "dev": "echo dev"}}),
        );

        assert_eq!(
            candidates(&words(&["alias@release", "deploy", ""]), &env.layout),
            vec!["dev".to_string(), "prod".to_string()]
        );
    }

    #[test]
    fn address_stops_at_a_leaf() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));

        // 叶子没有子层：后面不该冒出别的文件的 key
        assert!(candidates(&words(&["alias@release", "deploy", ""]), &env.layout).is_empty());
    }

    #[test]
    fn a_builtin_name_is_an_alias_name_at_the_first_word() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"file": "echo mine"}));

        // 名字自由了：磁盘上有就叫这个名字，同名的命令不再把它挤掉
        assert_eq!(get_completions("fi", &env.layout), vec!["file".to_string()]);
    }

    #[test]
    fn anonymous_file_is_not_completed_after_at() {
        let env = TestEnv::new();
        env.add_alias_file("", &json!({"hidden": "echo hi"}));
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        assert_eq!(
            address::complete_file_names("alias@", &env.layout),
            vec!["alias@release".to_string()]
        );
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
    fn leading_dot_completes_builtin_commands() {
        // 首词以 `.` 开头是内置命令；点后没有匹配的命令就是空
        let env = TestEnv::new();
        env.add_alias_file(
            "default",
            &json!({"git": {"tag": "git tag"}, "dev": "cargo run"}),
        );
        assert!(get_completions(".", &env.layout).contains(&".check".to_string()));
        assert!(get_completions(".g", &env.layout).is_empty());
        assert!(candidates(&words(&[".gi"]), &env.layout).is_empty());
    }

    /// 把命令行词表转成 `complete` 收到的 `args`。
    ///
    /// 第一词是命令名时自动加上 `.` 前缀：内置命令以 `.` 开头，各用例照写它自己的语法。
    fn words(list: &[&str]) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(first) = list.first()
            && builtin::parse_name(first).is_some()
        {
            args.push(format!(".{first}"));
            args.extend(list[1..].iter().map(|s| s.to_string()));
            return args;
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
        // 别名可选；没有 @ 时不补域名；内置命令不在第一词
        assert!(result.contains(&"hello".to_string()));
        assert!(!result.contains(&"work@".to_string()));
        assert!(!result.contains(&"alias@".to_string()));
        assert!(!result.contains(&"file".to_string()));
    }

    #[test]
    fn get_completions_offer_only_live_global_flags() {
        let env = TestEnv::new();
        // `--scope` 撤了：只剩版本与帮助
        assert!(get_completions("--s", &env.layout).is_empty());
        // `--paths` / `--check` 移到了 `byk .paths` / `byk .check`：第一词位置不再有它们
        assert!(get_completions("--p", &env.layout).is_empty());
        // `--command` 撤了，`-c` 也撤了：两个前缀都不该冒出候选
        assert!(get_completions("--c", &env.layout).is_empty());
        assert!(get_completions("--co", &env.layout).is_empty());
    }

    #[test]
    fn a_file_address_is_a_first_word() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        assert_eq!(
            get_completions("alias@r", &env.layout),
            vec!["alias@release".to_string()]
        );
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
    fn candidates_file_verbs_after_the_file() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["alias@ops.i"]), &env.layout),
            vec!["alias@ops.init".to_string()]
        );
        assert_eq!(
            candidates(&words(&["alias@ops."]), &env.layout),
            vec![
                "alias@ops.init".to_string(),
                "alias@ops.destroy".to_string(),
                "alias@ops.clear".to_string(),
                "alias@ops.set".to_string(),
                "alias@ops.remove".to_string(),
                "alias@ops.json".to_string(),
                "alias@ops.path".to_string(),
                "alias@ops.rename".to_string(),
                "alias@ops.clone".to_string(),
                "alias@ops.merge".to_string(),
                "alias@ops.link".to_string(),
                "alias@ops.trust".to_string(),
                "alias@ops.untrust".to_string(),
                "alias@ops.help".to_string()
            ]
        );
        // 空格形态是别名寻址：不产生方法候选
        assert!(
            !candidates(&words(&["alias@ops", "i"]), &env.layout)
                .iter()
                .any(|c| c.contains('.'))
        );
    }

    #[test]
    fn candidates_file_options() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["alias@ops.json", "--"]), &env.layout),
            vec![
                "--help".to_string(),
                "--expand".to_string(),
                "--no-check".to_string()
            ]
        );
        assert_eq!(
            candidates(&words(&["alias@ops.json", "--n"]), &env.layout),
            vec!["--no-check".to_string()]
        );
        assert_eq!(
            candidates(&words(&["alias@ops.destroy", "--"]), &env.layout),
            vec!["--help".to_string(), "--yes".to_string()]
        );
        assert!(candidates(&words(&["alias@ops.json", ""]), &env.layout).is_empty());
        assert!(candidates(&words(&["alias@ops.json", "--expand", ""]), &env.layout).is_empty());
        assert!(candidates(&words(&["hello", "--"]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_file_help_after_method() {
        let env = TestEnv::new();
        // `.help ` 之后补方法名
        assert!(
            candidates(&words(&["alias@ops.help", "se"]), &env.layout) == vec!["set".to_string()]
        );
        assert!(candidates(&words(&["alias@ops.help", "x"]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_file_options_after_positional() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["alias@ops.set", "build", "--"]), &env.layout),
            vec![
                "--help".to_string(),
                "--cmd".to_string(),
                "--cwd".to_string(),
                "--mode".to_string(),
                "--desc".to_string(),
                "--private".to_string(),
                "--no-private".to_string(),
                "--unset".to_string(),
                "--paths".to_string()
            ]
        );
        assert_eq!(
            candidates(&words(&["alias@ops.set", "build", "--c"]), &env.layout),
            vec!["--cmd".to_string(), "--cwd".to_string()]
        );
    }

    #[test]
    fn candidates_remove_completes_existing_keys() {
        let env = TestEnv::new();
        env.add_alias_file(
            "ops",
            &json!({"build": "echo hi", "web": {"deploy": "echo d"}}),
        );

        assert_eq!(
            candidates(&words(&["alias@ops.remove", ""]), &env.layout),
            vec![
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            candidates(&words(&["alias@ops.remove", "web."]), &env.layout),
            vec!["web.deploy".to_string()]
        );
        assert!(candidates(&words(&["alias@ops.remove", "build", ""]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_clone_completes_source_files() {
        let env = TestEnv::new();
        env.add_alias_file("src", &json!({"build": "echo hi"}));

        assert_eq!(
            candidates(&words(&["alias@ops.clone", "alias@"]), &env.layout),
            vec!["alias@src".to_string()]
        );
        assert!(candidates(&words(&["alias@ops.clone", "./x"]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_clone_completes_options_after_source() {
        let env = TestEnv::new();
        env.add_alias_file("src", &json!({"build": "echo hi"}));

        // 源已给之后仍能补其余选项
        assert_eq!(
            candidates(&words(&["alias@ops.clone", "alias@src", "-"]), &env.layout),
            vec![
                "--help".to_string(),
                "-h".to_string(),
                "--trust".to_string()
            ]
        );
        // 第二个源不补
        assert!(
            candidates(
                &words(&["alias@ops.clone", "alias@src", "work@"]),
                &env.layout
            )
            .is_empty()
        );
    }

    #[test]
    fn candidates_clone_completes_source_prefixes() {
        let env = TestEnv::new();

        assert_eq!(
            candidates(&words(&["alias@ops.clone", "git"]), &env.layout),
            vec!["github:".to_string(), "gitee:".to_string()]
        );
        assert_eq!(
            candidates(&words(&["alias@ops.clone", "gitee"]), &env.layout),
            vec!["gitee:".to_string()]
        );
        // 来源已给：不再补前缀
        assert!(
            candidates(&words(&["alias@ops.clone", "github:a/b", "j"]), &env.layout).is_empty()
        );
    }

    #[test]
    fn candidates_set_completes_existing_keys() {
        let env = TestEnv::new();
        env.add_alias_file(
            "ops",
            &json!({"build": "echo hi", "web": {"deploy": "echo d"}}),
        );

        assert_eq!(
            candidates(&words(&["alias@ops.set", ""]), &env.layout),
            vec![
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            candidates(&words(&["alias@ops.set", "web."]), &env.layout),
            vec!["web.deploy".to_string()]
        );
        // key 之后还能补选项
        assert_eq!(
            candidates(&words(&["alias@ops.set", "build", "--"]), &env.layout),
            vec![
                "--help".to_string(),
                "--cmd".to_string(),
                "--cwd".to_string(),
                "--mode".to_string(),
                "--desc".to_string(),
                "--private".to_string(),
                "--no-private".to_string(),
                "--unset".to_string(),
                "--paths".to_string()
            ]
        );
    }

    #[test]
    fn builtin_options_have_descriptions() {
        for flag in GLOBAL_FLAGS {
            assert!(describe_in(flag, false).is_some(), "{flag}");
        }
        for flag in ["--expand", "--no-check", "--yes"] {
            assert!(describe_in(flag, true).is_some(), "{flag}");
            assert!(describe_in(flag, false).is_none(), "{flag}");
        }
    }

    #[test]
    fn builtin_command_names_carry_descriptions() {
        assert_eq!(describe_in(".config", false), Some("edit byk's settings"));
        assert_eq!(
            format_candidate(".config", true, false, None),
            ".config\tedit byk's settings"
        );
    }

    #[test]
    fn candidates_builtin_command_verbs() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["config", ""]), &env.layout),
            vec![
                "list".to_string(),
                "get".to_string(),
                "set".to_string(),
                "unset".to_string(),
                "edit".to_string()
            ]
        );
    }

    #[test]
    fn builtin_descriptions_follow_the_addressed_command() {
        let env = TestEnv::new();
        let config =
            dynamic_descriptions(&words(&["config", ""]), &["list".to_string()], &env.layout);
        assert_eq!(
            config.get("list").map(String::as_str),
            Some("Show every setting")
        );
    }

    #[test]
    fn builtin_descriptions_cover_setting_paths() {
        let env = TestEnv::new();
        let map = dynamic_descriptions(
            &words(&["config", "set", ""]),
            &words(&["net.github", "domains."]),
            &env.layout,
        );
        assert_eq!(
            map.get("net.github").map(String::as_str),
            Some("How byk reaches GitHub files (gh-proxy is a mirror in mainland China)")
        );
    }

    #[test]
    fn format_candidate_plain_and_described() {
        assert_eq!(format_candidate("--help", false, false, None), "--help");
        assert_eq!(
            format_candidate("--help", true, false, None),
            "--help\tPrint help"
        );
        assert_eq!(format_candidate("build", true, false, None), "build");
        // 动词说明来自 `file` 的上下文，不在这张静态表里
        assert_eq!(format_candidate("init", true, false, None), "init");
        assert_eq!(
            format_candidate(".check", true, false, None),
            ".check\tcheck alias files for problems"
        );
        // 同名不同义：`file set --paths` 要拿到 `file` 自己的说明
        assert_eq!(
            format_candidate("--paths", true, true, None),
            "--paths\tPrepend directories to PATH (omit key)"
        );
        assert_eq!(
            format_candidate(
                "alias@release",
                true,
                false,
                Some("~/.fcbyk/alias/release.byk.json")
            ),
            "alias@release\t~/.fcbyk/alias/release.byk.json"
        );
        assert_eq!(
            format_candidate("alias@release", false, false, Some("ignored")),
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
    fn delegate_supports_exec_argv_passthrough() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({
                "git1": [1, "git", "@${args}"],
                "git2": [1, "git", "commit", "--amend", "@${...args}"],
                "joined": [1, "git", "${args}"],
                "plain": [1, "git", "status"],
                "named": [1, "git", "-C", "{dir}", "@${args}"],
                "ask": {"--cmd": [1, "git", "@${args}"], "--mode": "interactive"},
                "here": {"--cmd": [1, "git", "@${args}"], "--cwd": "/"}
            }),
        );

        assert_eq!(
            delegation_target(&words(&["git1", ""]), &env.layout),
            Some(words(&["git"]))
        );
        assert_eq!(
            delegation_target(&words(&["git1", "sta", ""]), &env.layout),
            Some(words(&["git", "sta"]))
        );
        assert_eq!(
            delegation_target(&words(&["git2", ""]), &env.layout),
            Some(words(&["git", "commit", "--amend"]))
        );

        for key in ["joined", "plain", "named", "ask", "here"] {
            assert_eq!(
                delegation_target(&words(&[key, ""]), &env.layout),
                None,
                "{key}"
            );
        }
    }

    #[test]
    fn delegate_to_byk_resolves_inside() {
        // `byk csh <TAB>` 等同 `byk .completion <TAB>`：byk 的命令行只能原地补
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"csh": "byk .completion ${...args}"}));

        let args = words(&["csh", ""]);
        let target = delegation_target(&args, &env.layout).expect("target");
        assert_eq!(target, vec!["byk".to_string(), ".completion".to_string()]);
        let inner = byk_target_words(&target, &args).expect("inner words");
        assert_eq!(inner, words(&["completion", ""]));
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
                "dir": "${FCBYK_HOME} ${args}"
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
    fn delegate_skips_groups_unknowns_and_address_without_key() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"grp": {"sub": "echo hi"}}));

        assert_eq!(delegation_target(&words(&["grp", ""]), &env.layout), None);
        assert_eq!(delegation_target(&words(&["nope", ""]), &env.layout), None);
        assert_eq!(
            delegation_target(&words(&["alias@tools"]), &env.layout),
            None
        );
    }

    #[test]
    fn delegate_works_with_file_address() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({
                "hello": "git branch ${args}",
                "direct": [1, "git", "branch", "@${args}"]
            }),
        );

        assert_eq!(
            delegation_target(&words(&["alias@tools", "hello", ""]), &env.layout),
            Some(words(&["git", "branch"]))
        );
        assert_eq!(
            delegation_target(&words(&["alias@tools", "direct", ""]), &env.layout),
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

    #[test]
    fn uniform_descriptions_requires_every_candidate_described() {
        let candidates = vec!["a".to_string(), "b".to_string()];
        let mut descriptions = HashMap::new();
        descriptions.insert("a".to_string(), "first".to_string());
        assert!(uniform_descriptions(&candidates, descriptions.clone(), false).is_none());

        descriptions.insert("b".to_string(), String::new());
        assert!(uniform_descriptions(&candidates, descriptions.clone(), false).is_none());

        descriptions.insert("b".to_string(), "second".to_string());
        let kept = uniform_descriptions(&candidates, descriptions, false).unwrap();
        assert_eq!(kept.len(), 2);

        // 静态说明也算覆盖：`--help` 不在动态表里也视为有摘要
        let candidates = vec!["--help".to_string(), "x".to_string()];
        let mut descriptions = HashMap::new();
        descriptions.insert("x".to_string(), "desc".to_string());
        assert!(uniform_descriptions(&candidates, descriptions, false).is_some());
    }

    #[test]
    fn address_completion_tags_array_commands() {
        let env = TestEnv::new();
        env.add_alias_file(
            "ops",
            &json!({
                "a": "echo a",
                "b": "echo b",
                "all": [2, "a", "b"],
                "run": [1, "git", "commit", "-m", "fix bug"],
                "dev": {
                    "test": "echo t",
                    "e2e": "echo e",
                    "all": [3, "test", "e2e"],
                    "check": {"--cmd": [2, "dev.test", "dev.e2e"], "--desc": "一键检查"}
                }
            }),
        );

        let root = resolve_completion(&words(&["alias@ops", ""]), &env.layout);
        assert_eq!(
            root.descriptions.get("all").map(String::as_str),
            Some("a, b #seq")
        );
        let exec_desc = format!(
            "{} #exec",
            crate::utils::quote::join(&[
                "git".into(),
                "commit".into(),
                "-m".into(),
                "fix bug".into()
            ])
        );
        assert_eq!(
            root.descriptions.get("run").map(String::as_str),
            Some(exec_desc.as_str())
        );
        assert_eq!(
            root.descriptions.get("dev").map(String::as_str),
            Some("Alias group #4")
        );

        let dev = resolve_completion(&words(&["alias@ops", "dev", ""]), &env.layout);
        assert_eq!(
            dev.descriptions.get("all").map(String::as_str),
            Some("dev.test, dev.e2e #seq")
        );
        assert_eq!(
            dev.descriptions.get("check").map(String::as_str),
            Some("一键检查 #seq")
        );
    }

    #[test]
    fn merged_conflict_description_carries_clash_tag() {
        let env = TestEnv::new();
        env.add_alias_file("one", &json!({"dup": "echo one"}));
        env.add_alias_file("two", &json!({"dup": "echo two"}));

        let resolved = resolve_completion(&words(&["d"]), &env.layout);
        assert_eq!(
            resolved.descriptions.get("dup").map(String::as_str),
            Some("multiple sources #clash")
        );
    }
}
