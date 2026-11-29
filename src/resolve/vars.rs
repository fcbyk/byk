//! 文件级变量替换（扫描期一次性完成）。
//!
//! 一张表（内置变量与文件 `$var` 合并，声明覆盖内置）、一种语法（`${name}`，名字同
//! shell 标识符）。裸 `$xx` 原样透传给 shell，`\${...}` 输出字面量，未命中或名字非法
//! 一律原样保留、不报错。
//!
//! 解析分两遍，不依赖 `$var` 的书写顺序：内置名按内置原值展开（`${byk_dir}` 的右侧
//! 指 `~/.byk`），其余按合并后的表迭代到不动点。迭代用快照而非原地替换，自引用
//! 才不会被逐轮放大。

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde_json::Value;

/// 当前平台（编译期注入，对齐 GitHub Release 命名）。
const PLATFORM: &str = env!("PLATFORM");

/// 闭包迭代上限。变量链远超此深度属于病态配置，止步即可。
const MAX_ROUNDS: usize = 8;

/// 变量表：名字 → 替换值。
pub type VarTable = BTreeMap<String, String>;

/// 当前别名文件所在目录的变量名。
///
/// 它没法进 `build_builtin_table`：同一份内置表会被所有文件共用，
/// 而这个值逐文件不同，由扫描阶段克隆一份局部表再注入。
pub const FILE_DIR_VAR: &str = "file_dir";

/// 别名文件专属依赖目录的变量名（`~/.byk/deps/global@<stem>`）。
///
/// 与 `file_dir` 同类：逐文件不同，由扫描阶段注入；只有全局别名文件
/// 注入，局部文件里的 `${deps_dir}` 按未命中规则原样保留。
pub const DEPS_DIR_VAR: &str = "deps_dir";

/// `$deps.pip` 专属 venv 的 bin 目录变量名。
///
/// 与 `deps_dir` 同类，由扫描阶段按文件注入；引用它才会进 `PATH`。
pub const DEPS_PIP_BIN_VAR: &str = "deps_pip_bin";

/// `$deps.npm` 专属 node_modules 的 `.bin` 目录变量名。
pub const DEPS_NPM_BIN_VAR: &str = "deps_npm_bin";

/// 跨平台 Python 命令名：Unix 是 `python3`，Windows 是 `python`。
///
/// 和 `$deps.pip` 选同一个解释器，只给 `$cmd` 之类的字符串用；它是命令名，
/// 不是绝对路径。
pub const PYTHON_VAR: &str = "python";

/// 允许被 `$var` 覆盖的内置变量名。
///
/// 内置变量绝大多数是目录，名字以 `_dir` / `_bin` 结尾、值是绝对路径；
/// `python` 是例外，值是跨平台的命令名。
pub const BUILTIN_NAMES: &[&str] = &[
    "byk_dir",
    "work_dir",
    FILE_DIR_VAR,
    DEPS_DIR_VAR,
    DEPS_PIP_BIN_VAR,
    DEPS_NPM_BIN_VAR,
    PYTHON_VAR,
];

/// 禁止在 `$var` 中声明的名字：会遮蔽别名参数占位符。
pub const RESERVED_DECL_NAMES: &[&str] = &["args"];

/// `$var` 声明被拒绝或冻结的原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarIssue {
    /// 名字不符合 `[A-Za-z_][A-Za-z0-9_]*`
    InvalidName(String),
    /// 与参数占位符重名（`${args}`）
    Reserved(String),
    /// 值里直接引用了自己，无法收敛
    SelfReference(String),
}

/// 面向用户的变量问题描述，不含 `Warning:` 前缀和文件路径。
pub fn describe_issue(issue: &VarIssue) -> String {
    match issue {
        VarIssue::InvalidName(n) => format!(
            "variable '${{{}}}' has an invalid name (expected [A-Za-z_][A-Za-z0-9_]*), ignored",
            n
        ),
        VarIssue::Reserved(n) => format!(
            "variable '${{{}}}' collides with an alias placeholder, declaration ignored",
            n
        ),
        VarIssue::SelfReference(n) => format!(
            "variable '${{{}}}' references itself and cannot be resolved, left as-is",
            n
        ),
    }
}

/// 变量名合法性：与 shell 标识符一致。
pub fn is_valid_var_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// 构建内置变量表。
///
/// 放与文件无关的内置变量：`byk_dir`（byk 的资源根，`~/.byk`，不是二进制目录）
/// 与 `work_dir`（调用 byk 时的进程工作目录，不受别名 `$cwd` 影响）；
/// `file_dir` 与 `deps_dir` 由扫描阶段按文件注入。
pub fn build_builtin_table(byk_root: &Path, work_dir: &Path) -> VarTable {
    let mut table = VarTable::new();
    table.insert(
        "byk_dir".to_string(),
        byk_root.to_string_lossy().into_owned(),
    );
    table.insert(
        "work_dir".to_string(),
        work_dir.to_string_lossy().into_owned(),
    );
    table.insert(
        PYTHON_VAR.to_string(),
        crate::deps::system_python().to_string(),
    );
    table
}

/// 单遍展开：只认 `${name}`，命中则替换，其余原样保留。
///
/// `\$` 被视为「交给 shell」的标记：两个字符原样输出，
/// 由 shell 自己做转义（`\${byk_dir}` 最终打印字面量 `${byk_dir}`）。
pub fn expand(input: &str, table: &VarTable) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < input.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'$') {
            out.push('\\');
            out.push('$');
            i += 2;
            continue;
        }

        if bytes[i] == b'$'
            && bytes.get(i + 1) == Some(&b'{')
            && let Some(close) = input[i + 2..].find('}')
        {
            let name = &input[i + 2..i + 2 + close];
            if let Some(value) = table.get(name) {
                out.push_str(value);
                i = i + 2 + close + 1;
                continue;
            }
        }

        let ch = input[i..].chars().next().unwrap_or_default();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// 判断字符串里是否有未被转义的 `${name}` 引用。
fn contains_var(input: &str, name: &str) -> bool {
    let needle = format!("${{{}}}", name);
    let bytes = input.as_bytes();
    let mut i = 0;

    while let Some(pos) = input[i..].find("${") {
        let at = i + pos;
        let escaped = at > 0 && bytes[at - 1] == b'\\';
        if !escaped && input[at..].starts_with(&needle) {
            return true;
        }
        i = at + 2;
    }

    false
}

/// 递归替换 JSON 中所有字符串值（key 不动）。
fn substitute_value(v: &mut Value, table: &VarTable) {
    match v {
        Value::String(s) => {
            let new = expand(s, table);
            if new != *s {
                *s = new;
            }
        }
        Value::Array(arr) => arr.iter_mut().for_each(|x| substitute_value(x, table)),
        Value::Object(obj) => obj.values_mut().for_each(|x| substitute_value(x, table)),
        _ => {}
    }
}

/// 平台映射取值：字符串直接用；对象取当前平台对应的值。
fn resolve_platform_value(val: &Value, platform: &str) -> Option<String> {
    if let Some(s) = val.as_str() {
        Some(s.to_string())
    } else if let Some(obj) = val.as_object() {
        obj.get(platform)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    } else {
        None
    }
}

/// 从文件根对象提取 `$var` 声明（已按平台解析）。
fn collect_declared(root: &serde_json::Map<String, Value>) -> BTreeMap<String, String> {
    let mut declared = BTreeMap::new();
    if let Some(vars) = root.get("$var").and_then(|v| v.as_object()) {
        for (k, v) in vars {
            if let Some(s) = resolve_platform_value(v, PLATFORM) {
                declared.insert(k.clone(), s);
            }
        }
    }
    declared
}

/// 合并内置表与声明，解析到不动点。
fn resolve_table(
    builtin: &VarTable,
    declared: &BTreeMap<String, String>,
) -> (VarTable, Vec<VarIssue>) {
    let mut issues: Vec<VarIssue> = Vec::new();
    let mut table = builtin.clone();
    let mut accepted: Vec<String> = Vec::new();

    fn check(name: &str, issues: &mut Vec<VarIssue>) -> bool {
        if !is_valid_var_name(name) {
            issues.push(VarIssue::InvalidName(name.to_string()));
            return false;
        }
        if RESERVED_DECL_NAMES.contains(&name) {
            issues.push(VarIssue::Reserved(name.to_string()));
            return false;
        }
        true
    }

    // 第一遍：内置名覆盖项按内置原值展开，右侧的 ${byk_dir} 指向内置值。
    for (name, raw) in declared {
        if !BUILTIN_NAMES.contains(&name.as_str()) || !check(name, &mut issues) {
            continue;
        }
        table.insert(name.clone(), expand(raw, builtin));
        accepted.push(name.clone());
    }

    // 第二遍：其余声明按已合并的表展开（能看到被覆盖后的内置值）。
    let merged_builtin = table.clone();
    for (name, raw) in declared {
        if BUILTIN_NAMES.contains(&name.as_str()) || !check(name, &mut issues) {
            continue;
        }
        table.insert(name.clone(), expand(raw, &merged_builtin));
        accepted.push(name.clone());
    }

    // 直接自引用无法收敛：冻结并告警，值原样保留。
    let frozen: HashSet<String> = accepted
        .iter()
        .filter(|name| table.get(*name).is_some_and(|v| contains_var(v, name)))
        .cloned()
        .collect();
    for name in &frozen {
        issues.push(VarIssue::SelfReference(name.clone()));
    }

    // 快照迭代消解交叉引用，与声明顺序无关。
    for _ in 0..MAX_ROUNDS {
        let snapshot = table.clone();
        let mut changed = false;
        for name in &accepted {
            if frozen.contains(name) {
                continue;
            }
            let current = snapshot.get(name).cloned().unwrap_or_default();
            let next = expand(&current, &snapshot);
            if next != current {
                table.insert(name.clone(), next);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    (table, issues)
}

/// 只解析出变量表，不改动文档：clone 用它展开 `$deps.files[].src`。
pub(crate) fn resolve_table_for(root: &Value, builtin: &VarTable) -> (VarTable, Vec<VarIssue>) {
    match root.as_object() {
        Some(object) => resolve_table(builtin, &collect_declared(object)),
        None => (builtin.clone(), Vec::new()),
    }
}

/// 扫描期入口：合并内置变量与 `$var`，对整个文件的字符串值做替换（原地修改）。
///
/// 返回被拒绝或冻结的声明，供调用方提示。
pub fn preprocess_vars(root: &mut Value, builtin: &VarTable) -> Vec<VarIssue> {
    let Some(obj) = root.as_object() else {
        // 根不是对象（单链接的数组）时没有 `$var` 可收集，
        // 但内置变量仍要展开，否则链接路径里的 `${file_dir}` 会用不上。
        substitute_value(root, builtin);
        return Vec::new();
    };
    let declared = collect_declared(obj);
    let (table, issues) = resolve_table(builtin, &declared);
    substitute_value(root, &table);
    issues
}

/// 文档级展开：内置变量加 `file_dir` / 可选 `deps_dir` 及两个 deps bin 目录，
/// 随后移除顶层 `$var`。
///
/// `file_dir` 由调用方按被处理文件的位置给出；`deps_dir` 按扫描语义给出：全局别名
/// 文件传 `~/.byk/deps/global@<stem>`（链接文件的 key 也是它），其余传 `None`。
/// 返回值是声明问题，供调用方提示。
pub fn expand_document(
    value: &mut Value,
    byk_root: &Path,
    work_dir: &Path,
    file_dir: &str,
    deps_dir: Option<&str>,
) -> Vec<VarIssue> {
    let mut vars = build_builtin_table(byk_root, work_dir);
    vars.insert(FILE_DIR_VAR.to_string(), file_dir.to_string());
    if let Some(deps_dir) = deps_dir {
        vars.insert(DEPS_DIR_VAR.to_string(), deps_dir.to_string());
        let deps_dir = Path::new(deps_dir);
        vars.insert(
            DEPS_PIP_BIN_VAR.to_string(),
            crate::deps::venv_bin(deps_dir)
                .to_string_lossy()
                .into_owned(),
        );
        vars.insert(
            DEPS_NPM_BIN_VAR.to_string(),
            crate::deps::node_modules_bin(deps_dir)
                .to_string_lossy()
                .into_owned(),
        );
    }
    expand_with(value, &vars)
}

/// 文档级展开：只认顶层 `$var`，不注入任何内置变量。
///
/// `${byk_dir}` / `${work_dir}` / `${file_dir}` / `${deps_dir}` 没有值时原样保留；
/// `$var` 里显式声明同名变量仍按普通声明生效。`$var` 展开后同样被移除。
pub fn expand_document_without_builtins(value: &mut Value) -> Vec<VarIssue> {
    expand_with(value, &VarTable::new())
}

pub(crate) fn expand_with(value: &mut Value, vars: &VarTable) -> Vec<VarIssue> {
    let issues = preprocess_vars(value, vars);
    if let Some(obj) = value.as_object_mut() {
        obj.remove("$var");
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn builtin() -> VarTable {
        let mut t = VarTable::new();
        t.insert("byk_dir".into(), "/home/u/.byk".into());
        t.insert("work_dir".into(), "/home/u/invoke".into());
        t.insert("file_dir".into(), "/home/u/proj/conf".into());
        t
    }

    fn run(root: Value) -> (Value, Vec<VarIssue>) {
        let mut v = root;
        let issues = preprocess_vars(&mut v, &builtin());
        (v, issues)
    }

    fn expand_doc(root: Value) -> (Value, Vec<VarIssue>) {
        let mut v = root;
        let issues = expand_document(
            &mut v,
            Path::new("/home/u/.byk"),
            Path::new("/home/u/invoke"),
            "/home/u/proj/conf",
            None,
        );
        (v, issues)
    }

    fn expand_doc_without_builtins(root: Value) -> (Value, Vec<VarIssue>) {
        let mut v = root;
        let issues = expand_document_without_builtins(&mut v);
        (v, issues)
    }

    // ---------- expand ----------

    #[test]
    fn expands_braced_builtin() {
        assert_eq!(
            expand("ls ${byk_dir}/tools", &builtin()),
            "ls /home/u/.byk/tools"
        );
    }

    #[test]
    fn bare_dollar_passthrough() {
        assert_eq!(expand("echo $byk $HOME", &builtin()), "echo $byk $HOME");
    }

    #[test]
    fn brace_prefix_concatenation() {
        assert_eq!(expand("${byk_dir}aaa", &builtin()), "/home/u/.bykaaa");
    }

    #[test]
    fn escaped_dollar_left_to_shell() {
        // 反斜杠保留，由 shell 处理成字面量
        assert_eq!(expand(r"echo \${byk_dir}", &builtin()), r"echo \${byk_dir}");
    }

    #[test]
    fn unknown_name_passthrough() {
        assert_eq!(expand("${nope}", &builtin()), "${nope}");
    }

    #[test]
    fn placeholder_forms_passthrough() {
        assert_eq!(expand("${0} ${...args}", &builtin()), "${0} ${...args}");
    }

    #[test]
    fn unterminated_brace_passthrough() {
        assert_eq!(expand("${byk", &builtin()), "${byk");
    }

    #[test]
    fn cjk_around_var_preserved() {
        assert_eq!(
            expand("中文${byk_dir}中文", &builtin()),
            "中文/home/u/.byk中文"
        );
    }

    // ---------- preprocess ----------

    #[test]
    fn substitutes_user_var() {
        let (v, issues) = run(json!({
            "$var": {"VER": "v1.2.0"},
            "run": {"$cmd": "tool --version ${VER}"}
        }));
        assert!(issues.is_empty());
        assert_eq!(v["run"]["$cmd"], json!("tool --version v1.2.0"));
    }

    #[test]
    fn builtin_expands_without_var_field() {
        let (v, issues) = run(json!({"hi": "echo ${byk_dir}"}));
        assert!(issues.is_empty());
        assert_eq!(v["hi"], json!("echo /home/u/.byk"));
    }

    #[test]
    fn work_dir_expands() {
        let (v, _) = run(json!({"p": "echo ${work_dir}"}));
        assert_eq!(v["p"], json!("echo /home/u/invoke"));
    }

    #[test]
    fn file_dir_expands() {
        let (v, _) = run(json!({"p": "echo ${file_dir}"}));
        assert_eq!(v["p"], json!("echo /home/u/proj/conf"));
    }

    #[test]
    fn user_var_overrides_builtin() {
        let (v, issues) = run(json!({"$var": {"byk_dir": "/tmp/x"}, "hi": "echo ${byk_dir}"}));
        assert!(issues.is_empty());
        assert_eq!(v["hi"], json!("echo /tmp/x"));
    }

    #[test]
    fn override_rhs_sees_builtin_value() {
        // 等号右边的 ${byk_dir} 指内置原值：local byk_dir = $byk_dir/tools
        let (v, _) = run(json!({
            "$var": {"byk_dir": "${byk_dir}/tools"},
            "hi": "echo ${byk_dir}"
        }));
        assert_eq!(v["hi"], json!("echo /home/u/.byk/tools"));
    }

    #[test]
    fn other_var_sees_overridden_builtin() {
        let (v, _) = run(json!({
            "$var": {"byk_dir": "/tmp/x", "T": "${byk_dir}/t"},
            "hi": "echo ${T}"
        }));
        assert_eq!(v["hi"], json!("echo /tmp/x/t"));
    }

    #[test]
    fn cross_reference_order_independent() {
        // 字母序 A 在前、依赖方向相反，仍应收敛
        let (v, issues) = run(json!({
            "$var": {"A": "1", "B": "${A}/x", "C": "${B}/y"},
            "hi": "echo ${C}"
        }));
        assert!(issues.is_empty());
        assert_eq!(v["hi"], json!("echo 1/x/y"));
    }

    #[test]
    fn self_reference_frozen_and_reported() {
        let (v, issues) = run(json!({"$var": {"A": "${A}x"}, "hi": "echo ${A}"}));
        assert_eq!(issues, vec![VarIssue::SelfReference("A".into())]);
        assert_eq!(v["hi"], json!("echo ${A}x"));
    }

    #[test]
    fn invalid_name_rejected() {
        let (v, issues) = run(json!({
            "$var": {"9bad": "x", "中文": "y"},
            "hi": "echo ${9bad}${中文}"
        }));
        assert!(issues.contains(&VarIssue::InvalidName("9bad".into())));
        assert!(issues.contains(&VarIssue::InvalidName("中文".into())));
        assert_eq!(v["hi"], json!("echo ${9bad}${中文}"));
    }

    #[test]
    fn reserved_name_rejected() {
        let (v, issues) = run(json!({"$var": {"args": "boom"}, "hi": "echo ${args}"}));
        assert_eq!(issues, vec![VarIssue::Reserved("args".into())]);
        assert_eq!(v["hi"], json!("echo ${args}"));
    }

    #[test]
    fn keys_not_substituted() {
        let (v, _) = run(json!({"$var": {"V": "1"}, "${V}": "echo hi"}));
        assert!(v.get("${V}").is_some());
    }

    #[test]
    fn nested_values_substituted() {
        let (v, _) = run(json!({
            "$var": {"V": "1"},
            "g": {"$cmd": "run ${V}", "sub": {"$cmd": "x ${V}"}}
        }));
        assert_eq!(v["g"]["$cmd"], json!("run 1"));
        assert_eq!(v["g"]["sub"]["$cmd"], json!("x 1"));
    }

    #[test]
    fn platform_map_value_resolved() {
        let (v, _) = run(json!({
            "$var": {"BASE": {
                "linux-x86_64": "https://linux.example",
                "windows-x64": "https://win.example",
                "darwin-arm64": "https://mac.example"
            }},
            "d": "${BASE}/tool"
        }));
        // 以编译期注入的 PLATFORM 为准，避免测试假设与实际平台命名漂移。
        let expected = match PLATFORM {
            "linux-x86_64" => "https://linux.example/tool",
            "windows-x64" => "https://win.example/tool",
            "darwin-arm64" => "https://mac.example/tool",
            other => panic!("platform map in this test is missing a key for {other}"),
        };
        assert_eq!(v["d"], json!(expected));
    }

    #[test]
    fn platform_map_missing_leaves_var_undefined() {
        let (v, _) = run(json!({"$var": {"X": {"nonexistent": "y"}}, "d": "${X}/t"}));
        assert_eq!(v["d"], json!("${X}/t"));
    }

    #[test]
    fn cycle_terminates() {
        let (v, _) = run(json!({"$var": {"A": "${B}", "B": "${A}"}, "d": "${A}"}));
        assert!(v["d"].is_string());
    }

    #[test]
    fn array_root_expands_builtin() {
        // 链接文件根是数组，没有 $var，但 ${file_dir} 之类仍要展开
        let (v, issues) = run(json!(["${byk_dir}/x.json", "${nope}/y.json"]));
        assert!(issues.is_empty());
        assert_eq!(v[0], json!("/home/u/.byk/x.json"));
        assert_eq!(v[1], json!("${nope}/y.json"));
    }

    #[test]
    fn expand_document_array_root_expands_without_var() {
        let (v, issues) = expand_doc(json!([
            "${byk_dir}/bin",
            {"p": "${file_dir}"},
            "${nope}"
        ]));
        assert!(issues.is_empty());
        assert_eq!(
            v,
            json!([
                "/home/u/.byk/bin",
                {"p": "/home/u/proj/conf"},
                "${nope}"
            ])
        );
    }

    #[test]
    fn expand_document_without_var_expands_object() {
        let (v, issues) = expand_doc(json!({"run": "echo ${work_dir}", "n": 1}));
        assert!(issues.is_empty());
        assert_eq!(v, json!({"run": "echo /home/u/invoke", "n": 1}));
    }

    #[test]
    fn without_builtins_expands_only_user_vars() {
        let (v, issues) = expand_doc_without_builtins(json!({
            "$var": {"P": "X", "Q": "${P}/y"},
            "a": "${Q}",
            "b": "${byk_dir} ${work_dir} ${file_dir} ${python}",
        }));
        assert!(issues.is_empty());
        assert_eq!(v["a"], json!("X/y"));
        assert_eq!(
            v["b"],
            json!("${byk_dir} ${work_dir} ${file_dir} ${python}")
        );
        assert!(v.get("$var").is_none());
    }

    #[test]
    fn without_builtins_builtin_name_is_an_ordinary_var() {
        let (v, issues) = expand_doc_without_builtins(json!({
            "$var": {"byk_dir": "/custom"},
            "a": "${byk_dir}/x"
        }));
        assert!(issues.is_empty());
        assert_eq!(v["a"], json!("/custom/x"));
    }

    #[test]
    fn without_builtins_still_reports_var_issues() {
        let (v, issues) = expand_doc_without_builtins(json!({"$var": {"A": "${A}x"}, "a": "${A}"}));
        assert_eq!(issues, vec![VarIssue::SelfReference("A".into())]);
        assert_eq!(v["a"], json!("${A}x"));
    }

    #[test]
    fn expand_document_non_object_root_expands_and_preserves_scalars() {
        let (v, issues) = expand_doc(json!("${byk_dir}/x"));
        assert!(issues.is_empty());
        assert_eq!(v, json!("/home/u/.byk/x"));

        let (v, issues) = expand_doc(json!(42));
        assert!(issues.is_empty());
        assert_eq!(v, json!(42));
    }

    #[test]
    fn shell_vars_passthrough() {
        let (v, issues) = run(json!({"run": {"$cmd": "echo $HOME ${HOME}"}}));
        assert!(issues.is_empty());
        assert_eq!(v["run"]["$cmd"], json!("echo $HOME ${HOME}"));
    }

    #[test]
    fn paths_array_substituted() {
        let (v, _) = run(json!({"$paths": ["${byk_dir}/bin"], "b": "make"}));
        assert_eq!(v["$paths"][0], json!("/home/u/.byk/bin"));
    }

    #[test]
    fn build_builtin_table_values() {
        let t = build_builtin_table(&PathBuf::from("/r/.byk"), &PathBuf::from("/r/proj"));
        assert_eq!(t["byk_dir"], "/r/.byk");
        assert_eq!(t["work_dir"], "/r/proj");
        assert_eq!(t[PYTHON_VAR], crate::deps::system_python());
        // file_dir 逐文件不同，不能出现在共享表里
        assert_eq!(t.len(), 3);
        assert!(!t.contains_key("file_dir"));
    }

    #[test]
    fn every_builtin_name_is_a_directory_or_the_python_command() {
        for name in BUILTIN_NAMES {
            assert!(
                name.ends_with("_dir") || name.ends_with("_bin") || *name == PYTHON_VAR,
                "{name} should be a directory variable or {PYTHON_VAR}"
            );
        }
    }

    #[test]
    fn python_var_expands_to_platform_command() {
        let (v, issues) = expand_doc(json!({"run": "echo ${python}"}));
        assert!(issues.is_empty());
        assert_eq!(
            v,
            json!({"run": format!("echo {}", crate::deps::system_python())})
        );
    }

    #[test]
    fn deps_bin_vars_expand_from_deps_dir() {
        let deps_dir = "/home/u/.byk/deps/global@ops";
        let mut value = json!({"$paths": [
            "${deps_pip_bin}",
            "${deps_npm_bin}",
            "${cwd_node_bin}"
        ]});
        let issues = expand_document(
            &mut value,
            Path::new("/home/u/.byk"),
            Path::new("/home/u/invoke"),
            "/home/u/proj/conf",
            Some(deps_dir),
        );

        assert!(issues.is_empty());
        assert_eq!(
            value["$paths"][0],
            json!(
                crate::deps::venv_bin(Path::new(deps_dir))
                    .to_string_lossy()
                    .into_owned()
            )
        );
        assert_eq!(
            value["$paths"][1],
            json!(
                crate::deps::node_modules_bin(Path::new(deps_dir))
                    .to_string_lossy()
                    .into_owned()
            )
        );
        // 运行期变量不参与扫描期展开，留给执行期按工作目录替换
        assert_eq!(value["$paths"][2], json!("${cwd_node_bin}"));
    }

    #[test]
    fn deps_bin_vars_stay_literal_without_deps_dir() {
        let (value, _) = expand_doc(json!({"p": "${deps_pip_bin}"}));
        assert_eq!(value["p"], json!("${deps_pip_bin}"));
    }

    #[test]
    fn valid_var_name_rules() {
        assert!(is_valid_var_name("FOO"));
        assert!(is_valid_var_name("_x1"));
        assert!(is_valid_var_name("byk"));
        assert!(!is_valid_var_name("1x"));
        assert!(!is_valid_var_name("a-b"));
        assert!(!is_valid_var_name(""));
        assert!(!is_valid_var_name("中文"));
    }
}
