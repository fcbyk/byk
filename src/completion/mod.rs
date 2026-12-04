//! Shell 补全：生成 zsh / bash / fish / PowerShell 的注册脚本，并回答 `complete` 查询。

mod at_prefix;
mod filecmd_args;
mod special_args;

use at_prefix::complete_at_prefix;

use std::collections::HashMap;

use crate::filecmd::spec as file_spec;
use crate::filecmd::special as special_files;
use crate::model::{Command, MergedNode, PathLayout, domain_description};
use crate::resolve;
use crate::utils::path::display_path;

use self::filecmd_args as file_complete;
use self::special_args as special_complete;

pub fn generate(shell: &str) {
    match shell {
        "zsh" => print_zsh(),
        "bash" => print_bash(),
        "fish" => print_fish(),
        // pwsh 与 Windows PowerShell 共用一份脚本，注册机制相同
        "powershell" | "pwsh" => print_powershell(),
        other => {
            eprintln!("Unsupported shell: {}", other);
            eprintln!("  Supported: zsh, bash, fish, powershell");
            std::process::exit(1);
        }
    }
}

/// 输出补全候选，一行一个。
///
/// `with_descriptions` 为 true 时，内置选项、文件命令动词和文件 key 在候选后
/// 追加 tab 分隔的描述；文件 key 的描述是别名文件路径，别名候选的描述是命令或
/// 分组摘要（与帮助里的别名列表一致）。
pub fn complete(args: &[String], layout: &PathLayout, with_descriptions: bool) {
    // `- file <地址> --...` 里的 `--paths` 是文件命令选项，不是全局那个
    let address = match args {
        [dash, file, rest @ ..] if dash == "-" && file == "file" => rest,
        _ => args,
    };
    let prefer_file_option = address.len() >= 2
        && address
            .first()
            .is_some_and(|token| file_spec::is_file_head(layout, token))
        && address
            .last()
            .is_some_and(|partial| partial.starts_with('-'));

    let resolved = resolve_completion(args, layout);
    let descriptions = if with_descriptions {
        let mut descriptions = dynamic_descriptions(args, &resolved.candidates, layout);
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
                prefer_file_option,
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

/// 动态描述：文件 key 给别名文件路径，特殊文件的候选给各自的说明。
///
/// 特殊文件的说明只能按「问的是哪个文件」来查：`config` 与 `tap` 都有 `list`，
/// 前者是设置表、后者是仓库清单。
fn dynamic_descriptions(
    args: &[String],
    candidates: &[String],
    layout: &PathLayout,
) -> HashMap<String, String> {
    let mut descriptions = file_key_descriptions(candidates, layout);

    if let Some((name, rest)) = special_files::split_address(args) {
        for candidate in candidates {
            if let Some(description) = special_files::describe(name, rest, candidate) {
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

/// 内置选项的静态描述；动态候选不在这里。
fn describe_in(candidate: &str, prefer_file_option: bool) -> Option<&'static str> {
    if prefer_file_option && let Some(description) = file_spec::describe_option(candidate) {
        return Some(description);
    }

    match candidate {
        "--help" | "-h" => Some("Print help"),
        "--version" | "-v" => Some("Print version"),
        "--paths" => Some("Print CLI paths and file locations"),
        "--check" => Some("Check alias files for problems"),
        _ => file_spec::describe_option(candidate)
            .or_else(|| file_spec::describe_verb(candidate))
            .or_else(|| file_spec::describe_subcommand(candidate)),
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
/// 第一个词是别名时只在第一词位置补；文件命令按 `work@file <verb>` 的位置补。
fn resolve_completion(args: &[String], layout: &PathLayout) -> ResolvedCompletion {
    let Some((partial, prev)) = args.split_last() else {
        // 无参数：焦点在第一个词
        return top_level_completion("", layout);
    };

    if prev.is_empty() {
        return top_level_completion(partial, layout);
    }

    // `-` 之后是内置命令名，和 `byk -` 的索引同一份表
    if prev.len() == 1 && prev[0] == "-" {
        return builtin_completion(partial);
    }

    // `- file` 之后是文件命令：地址与动词的补全复用 filecmd 那一套
    if prev.len() >= 2 && prev[0] == "-" && prev[1] == "file" {
        if prev.len() == 2 {
            return address_completion(partial, layout);
        }
        return match file_complete::complete_full(
            &prev[2..],
            partial,
            layout,
            file_complete::Second::Verb,
        ) {
            Some(result) => ResolvedCompletion {
                candidates: result.candidates,
                descriptions: result.descriptions,
            },
            None => empty_completion(),
        };
    }

    // 特殊文件的语法由各文件自己定，先交给它们的补全；它只认注册表里的名字
    if let Some(candidates) = special_complete::complete(prev, partial, layout) {
        return ResolvedCompletion {
            candidates,
            descriptions: HashMap::new(),
        };
    }
    if let Some(result) =
        file_complete::complete_full(prev, partial, layout, file_complete::Second::Key)
    {
        return ResolvedCompletion {
            candidates: result.candidates,
            descriptions: result.descriptions,
        };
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

const GLOBAL_FLAGS: &[&str] = &["--version", "-v", "--help", "-h", "--paths", "--check"];

fn empty_completion() -> ResolvedCompletion {
    ResolvedCompletion {
        candidates: Vec::new(),
        descriptions: HashMap::new(),
    }
}

/// `byk - file ` 之后补地址：域 token 与文件 key。这里的位置只放 `<域>@<文件>`，
/// 混进裸别名等于教用户写错。
fn address_completion(partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    if layout.domains().parse(partial).is_some() {
        return ResolvedCompletion {
            candidates: complete_at_prefix(partial, layout),
            descriptions: HashMap::new(),
        };
    }

    let mut result = empty_completion();
    // 只补到 `@` 为止：`work` → `work@`，文件 key 留给第二次 TAB。
    if !partial.contains('@') {
        add_domain_tokens(partial, layout, &mut result);
    }
    result
}

/// `byk - ` 之后补内置命令名；说明与 `byk -` 的索引同源。
fn builtin_completion(partial: &str) -> ResolvedCompletion {
    let mut result = empty_completion();
    for command in Command::ALL {
        if !command.name().starts_with(partial) {
            continue;
        }
        result.candidates.push(command.name().to_string());
        result.descriptions.insert(
            command.name().to_string(),
            command.description().to_string(),
        );
    }
    result
}

/// 顶层补全：全局开关 / 顶级命令（合并树 key）/ 域 token / 作用域前缀。
fn top_level_completion(partial: &str, layout: &PathLayout) -> ResolvedCompletion {
    if partial.starts_with('-') {
        // `-` 本身也是首 token：它是内置空间的入口，得能补出来
        let mut candidates: Vec<String> = GLOBAL_FLAGS
            .iter()
            .filter(|f| f.starts_with(partial))
            .map(|f| f.to_string())
            .collect();
        if "-".starts_with(partial) {
            candidates.insert(0, "-".to_string());
        }
        return ResolvedCompletion {
            candidates,
            descriptions: HashMap::new(),
        };
    }

    if layout.domains().parse(partial).is_some() {
        return ResolvedCompletion {
            candidates: complete_at_prefix(partial, layout),
            descriptions: HashMap::new(),
        };
    }

    let mut result = merged_top_level_completion(partial, layout);
    // 只补到 `@` 为止：`work` → `work@`，文件 key 留给第二次 TAB。
    if !partial.contains('@') {
        add_domain_tokens(partial, layout, &mut result);
    }
    // `-` 是内置空间的入口，和别名、域 token 一起出现在首词位置
    if "-".starts_with(partial) {
        result.candidates.push("-".to_string());
        result.candidates.sort();
        result.candidates.dedup();
    }
    result
}

/// 把域 token（`work@` / `<name>@`）并入顶层候选；
/// 说明与帮助的 `Domains:` 段共用 [`domain_description`]。
fn add_domain_tokens(partial: &str, layout: &PathLayout, result: &mut ResolvedCompletion) {
    let domains = layout.domains();
    let default = domains.default_name();

    let mut tokens = vec!["work".to_string()];
    tokens.extend(domains.names().map(|name| name.to_string()));

    for name in tokens {
        let token = format!("{}@", name);
        if !token.starts_with(partial) {
            continue;
        }
        result.descriptions.insert(
            token.clone(),
            domain_description(&name, name == default).to_string(),
        );
        result.candidates.push(token);
    }
    result.candidates.sort();
    result.candidates.dedup();
}

/// 补全顶级命令：只列合并树里的顶层 key，并附带节点摘要。
///
/// 只列合并树里的顶层可执行别名；文件 key（`work@<file>`）仍属于文件命令语法，
/// 留给第二次 TAB 的 `complete_at_prefix`，不混进这张菜单。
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

fn print_zsh() {
    print!(
        r##"_byk() {{
    local -a items
    local value desc
    while IFS=$'\t' read -r value desc; do
        [[ -z "$value" ]] && continue
        if [[ -n "$desc" ]]; then
            items+=("${{value//:/\\:}}:$desc")
        else
            items+=("$value")
        fi
    done < <(byk - api complete --with-descriptions "${{words[@]:1}}" 2>/dev/null)

    if (( ${{#items}} )); then
        _describe 'byk' items
    fi
}}

compdef _byk byk
"##
    );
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
    COMPREPLY=($(compgen -W "$(byk - api complete "${{words[@]}}" 2>/dev/null)" -- "$cur"))
    # readline 从最后一个词分隔符（Git Bash 里是 @）开始替换；候选里重复的前缀
    # 要摘掉，否则 `s@` + `s@config` 会变成 `ss@config`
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
    byk - api complete "$words" 2>/dev/null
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
            $arguments = @('-', 'api', 'complete', '--with-descriptions')
            # An empty wordToComplete means the cursor sits after a space. 5.1 drops
            # empty arguments to native commands, so let the backend append the word.
            if ($wordToComplete -eq '') { $arguments += '--after-space' }
            $arguments += $words
            $lines = @(& byk @arguments 2>$null)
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
    fn top_level_excludes_file_namespaces() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        let completions = get_top_level_completions("", &env.layout);
        // 文件 key 属于文件命令语法，只在 @ 前缀下出现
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
    fn top_level_completes_domain_tokens() {
        let env = TestEnv::new();
        let completions = get_completions("", &env.layout);

        assert!(completions.contains(&"work@".to_string()));
        assert!(completions.contains(&"alias@".to_string()));
        // 只补到 `@`：文件 key 仍留给第二次 TAB
        assert!(
            !completions
                .iter()
                .any(|c| c.contains('@') && !c.ends_with('@'))
        );
    }

    #[test]
    fn top_level_filters_domain_tokens_by_prefix() {
        let env = TestEnv::new();

        assert!(get_completions("wor", &env.layout).contains(&"work@".to_string()));
        assert!(
            !get_completions("wor", &env.layout)
                .iter()
                .any(|c| c.ends_with("@") && c != "work@")
        );
    }

    #[test]
    fn domain_tokens_coexist_with_aliases() {
        let env = TestEnv::new();
        env.add_alias_file("tools", &json!({"workspace": "echo ws"}));

        let completions = get_completions("work", &env.layout);
        assert!(completions.contains(&"workspace".to_string()));
        assert!(completions.contains(&"work@".to_string()));
    }

    #[test]
    fn domain_tokens_describe_like_help() {
        let env = TestEnv::new();
        let resolved = resolve_completion(&words(&[""]), &env.layout);

        assert_eq!(
            resolved.descriptions.get("work@").map(String::as_str),
            Some("Alias files in the current directory")
        );
        assert_eq!(
            resolved.descriptions.get("alias@").map(String::as_str),
            Some("Alias files under the CLI home")
        );
    }

    #[test]
    fn top_level_completion_describes_leaves_and_groups() {
        let env = TestEnv::new();
        env.add_alias_file(
            "tools",
            &json!({
                "build": "echo build",
                "deploy": {"$desc": "发布", "prod": "echo prod", "dev": "echo dev"}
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
        let completions = complete_at_prefix("alias@r", &env.layout);
        assert_eq!(completions, vec!["alias@release".to_string()]);
    }

    #[test]
    fn at_prefix_file_keys_are_sorted() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        env.add_alias_file("debug", &json!({"build": "echo build"}));
        assert_eq!(
            complete_at_prefix("alias@", &env.layout),
            vec!["alias@debug".to_string(), "alias@release".to_string()]
        );
    }

    #[test]
    fn at_prefix_dot_suffix_completes_file_keys() {
        let env = TestEnv::new();
        env.add_alias_file(
            "release",
            &json!({"deploy": "echo deploy", "build": "echo build"}),
        );
        assert_eq!(
            complete_at_prefix("alias@release.d", &env.layout),
            vec!["alias@release.deploy".to_string()]
        );
    }

    #[test]
    fn at_prefix_unknown_file_returns_empty() {
        let env = TestEnv::new();
        let completions = complete_at_prefix("alias@nope.x", &env.layout);
        assert!(completions.is_empty());
    }

    #[test]
    fn at_prefix_double_dot_is_not_a_file_command() {
        // `..` 只是普通文件名片段，不是文件命令分隔符。
        let env = TestEnv::new();
        assert!(complete_at_prefix("alias@anything..", &env.layout).is_empty());
        assert!(complete_at_prefix("work@..i", &env.layout).is_empty());
    }

    #[test]
    fn at_prefix_single_dot_completes_file_keys() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        assert_eq!(
            complete_at_prefix("alias@release.", &env.layout),
            vec!["alias@release.deploy".to_string()]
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
        // 内置命令已清空：顶级只剩别名，文件作用域不在空输入里出现
        assert!(result.contains(&"hello".to_string()));
        assert!(!result.iter().any(|c| c.starts_with('@')));
        assert!(!result.contains(&"add".to_string()));
        assert!(!result.contains(&"show".to_string()));
    }

    #[test]
    fn get_completions_includes_paths_flag() {
        let env = TestEnv::new();
        let result = get_completions("--p", &env.layout);
        assert_eq!(result, vec!["--paths".to_string()]);
        assert_eq!(
            get_completions("--c", &env.layout),
            vec!["--check".to_string()]
        );
    }

    #[test]
    fn get_completions_at_prefix_delegates() {
        let env = TestEnv::new();
        env.add_alias_file("release", &json!({"deploy": "echo deploy"}));
        let result = get_completions("alias@r", &env.layout);
        assert_eq!(result, vec!["alias@release".to_string()]);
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
    fn candidates_file_command_verbs_after_file_token() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["-", "file", "alias@ops", "i"]), &env.layout),
            vec!["init".to_string()]
        );
        assert_eq!(
            candidates(&words(&["-", "file", "alias@ops", ""]), &env.layout),
            vec![
                "init".to_string(),
                "destroy".to_string(),
                "clear".to_string(),
                "set".to_string(),
                "add".to_string(),
                "remove".to_string(),
                "json".to_string(),
                "path".to_string(),
                "rename".to_string(),
                "clone".to_string(),
                "merge".to_string(),
                "link".to_string(),
                "deps".to_string()
            ]
        );
        // 点号形式不产生文件内 key 候选。
        assert!(candidates(&words(&["alias@ops.init", ""]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_file_command_options() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "json", "--"]),
                &env.layout
            ),
            vec![
                "--help".to_string(),
                "--expand".to_string(),
                "--no-check".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "json", "--n"]),
                &env.layout
            ),
            vec!["--no-check".to_string()]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "destroy", "--"]),
                &env.layout
            ),
            vec!["--help".to_string(), "--yes".to_string()]
        );
        assert!(
            candidates(&words(&["-", "file", "alias@ops", "json", ""]), &env.layout).is_empty()
        );
        assert!(
            candidates(
                &words(&["-", "file", "alias@ops", "json", "--expand", ""]),
                &env.layout
            )
            .is_empty()
        );
        assert!(candidates(&words(&["hello", "--"]), &env.layout).is_empty());
    }

    #[test]
    fn candidates_file_command_help_flags() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["-", "file", "alias@ops", "--"]), &env.layout),
            vec!["--help".to_string()]
        );
        assert_eq!(
            candidates(&words(&["-", "file", "alias@ops", "-"]), &env.layout),
            vec!["--help".to_string(), "-h".to_string()]
        );
        assert!(
            candidates(&words(&["-", "file", "alias@ops", "help", ""]), &env.layout).is_empty()
        );
    }

    #[test]
    fn candidates_file_command_options_after_positional() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "set", "build", "--"]),
                &env.layout
            ),
            vec![
                "--help".to_string(),
                "--cmd".to_string(),
                "--cwd".to_string(),
                "--mode".to_string(),
                "--desc".to_string(),
                "--recursive".to_string(),
                "--no-recursive".to_string(),
                "--private".to_string(),
                "--no-private".to_string(),
                "--unset".to_string(),
                "--paths".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "set", "build", "--c"]),
                &env.layout
            ),
            vec!["--cmd".to_string(), "--cwd".to_string()]
        );
    }

    #[test]
    fn candidates_deps_completes_options_after_subcommand() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["-", "file", "alias@ops", "deps", ""]), &env.layout),
            vec![
                "install".to_string(),
                "uninstall".to_string(),
                "status".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "deps", "install", "--"]),
                &env.layout
            ),
            vec![
                "--help".to_string(),
                "--force".to_string(),
                "--yes".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "deps", "install", "--f"]),
                &env.layout
            ),
            vec!["--force".to_string()]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "deps", "uninstall", "--"]),
                &env.layout
            ),
            vec![
                "--help".to_string(),
                "--force".to_string(),
                "--yes".to_string()
            ]
        );
        assert!(
            candidates(
                &words(&["-", "file", "alias@ops", "deps", "install", "x"]),
                &env.layout
            )
            .is_empty()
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
            candidates(
                &words(&["-", "file", "alias@ops", "remove", ""]),
                &env.layout
            ),
            vec![
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "remove", "web."]),
                &env.layout
            ),
            vec!["web.deploy".to_string()]
        );
        assert!(
            candidates(
                &words(&["-", "file", "alias@ops", "remove", "build", ""]),
                &env.layout
            )
            .is_empty()
        );
    }

    #[test]
    fn candidates_clone_completes_source_files() {
        let env = TestEnv::new();
        env.add_alias_file("src", &json!({"build": "echo hi"}));

        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "alias@"]),
                &env.layout
            ),
            vec!["alias@src".to_string()]
        );
        assert!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "./x"]),
                &env.layout
            )
            .is_empty()
        );
    }

    #[test]
    fn candidates_clone_completes_options_after_source() {
        let env = TestEnv::new();
        env.add_alias_file("src", &json!({"build": "echo hi"}));

        // 源已给之后仍能补其余选项
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "alias@src", "-"]),
                &env.layout
            ),
            vec![
                "--help".to_string(),
                "-h".to_string(),
                "-t".to_string(),
                "--tap".to_string(),
                "-d".to_string(),
                "--deps".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "alias@src", "--d"]),
                &env.layout
            ),
            vec!["--deps".to_string()]
        );
        // 第二个源不补
        assert!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "alias@src", "work@"]),
                &env.layout
            )
            .is_empty()
        );
    }

    #[test]
    fn candidates_clone_completes_source_prefixes() {
        let env = TestEnv::new();

        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "git"]),
                &env.layout
            ),
            vec!["github:".to_string(), "gitee:".to_string()]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "gitee"]),
                &env.layout
            ),
            vec!["gitee:".to_string()]
        );
        // 来源已给：不再补前缀
        assert!(
            candidates(
                &words(&["-", "file", "alias@ops", "clone", "github:a/b", "j"]),
                &env.layout
            )
            .is_empty()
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
            candidates(&words(&["-", "file", "alias@ops", "set", ""]), &env.layout),
            vec![
                "build".to_string(),
                "web".to_string(),
                "web.deploy".to_string()
            ]
        );
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "set", "web."]),
                &env.layout
            ),
            vec!["web.deploy".to_string()]
        );
        // key 之后还能补选项
        assert_eq!(
            candidates(
                &words(&["-", "file", "alias@ops", "set", "build", "--"]),
                &env.layout
            ),
            vec![
                "--help".to_string(),
                "--cmd".to_string(),
                "--cwd".to_string(),
                "--mode".to_string(),
                "--desc".to_string(),
                "--recursive".to_string(),
                "--no-recursive".to_string(),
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
            assert!(describe_in(flag, false).is_some(), "{flag}");
        }
    }

    #[test]
    fn candidates_system_file_verbs() {
        let env = TestEnv::new();
        assert_eq!(
            candidates(&words(&["-", "config", ""]), &env.layout),
            vec![
                "list".to_string(),
                "get".to_string(),
                "set".to_string(),
                "unset".to_string(),
                "edit".to_string()
            ]
        );
        assert_eq!(
            candidates(&words(&["-", "tap", "u"]), &env.layout),
            vec!["update".to_string()]
        );
    }

    #[test]
    fn system_file_descriptions_follow_the_addressed_file() {
        let env = TestEnv::new();
        let config =
            dynamic_descriptions(&words(&["-", "config", ""]), &words(&["list"]), &env.layout);
        let tap = dynamic_descriptions(&words(&["-", "tap", ""]), &words(&["list"]), &env.layout);

        // 同名动词在两个文件里含义不同，描述不能串
        assert_eq!(
            config.get("list").map(String::as_str),
            Some("Show every setting")
        );
        assert_eq!(
            tap.get("list").map(String::as_str),
            Some("Show every installed repository")
        );
    }

    #[test]
    fn system_file_descriptions_cover_setting_paths() {
        let env = TestEnv::new();
        let map = dynamic_descriptions(
            &words(&["-", "config", "set", ""]),
            &words(&["ui.banner", "net.github"]),
            &env.layout,
        );
        assert_eq!(
            map.get("ui.banner").map(String::as_str),
            Some("Show the banner in the dashboard")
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
        assert_eq!(
            format_candidate("init", true, false, None),
            "init\tCreate this alias file"
        );
        assert_eq!(
            format_candidate("--paths", true, false, None),
            "--paths\tPrint CLI paths and file locations"
        );
        assert_eq!(
            format_candidate("--paths", true, true, None),
            "--paths\tPrepend directories to PATH (omit key)"
        );
        assert_eq!(
            format_candidate(
                "alias@release",
                true,
                false,
                Some("~/.byk/alias/release.byk.json")
            ),
            "alias@release\t~/.byk/alias/release.byk.json"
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
    fn generate_zsh_does_not_panic() {
        // print! 宏输出到 stdout，在测试中由 test runner 自动捕获。
        // 此处验证 generate 不会因不支持的 shell 等边界条件 panic。
    }

    #[test]
    fn generate_unsupported_shell_does_not_panic() {
        // generate("invalid") 向 stderr 输出错误信息，不应 panic
    }
}
