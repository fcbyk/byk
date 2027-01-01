//! 文件级变量替换（扫描期一次性完成）。
//!
//! 一张表（内置变量与文件 `--var` 合并，声明覆盖内置）、一种语法（`${name}`，名字同
//! shell 标识符）。裸 `$xx` 原样透传给 shell，`\${...}` 输出字面量，未命中或名字非法
//! 一律原样保留、不报错。
//!
//! 解析分两遍，不依赖 `--var` 的书写顺序：内置名按内置原值展开（`${FCBYK_HOME}` 的右侧
//! 指 `~/.fcbyk`），其余按合并后的表迭代到不动点。迭代用快照而非原地替换，自引用
//! 才不会被逐轮放大。

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::i18n::trf;
use crate::utils::path::dir_of;
use serde_json::Value;

use super::deps_dir;

/// 当前平台（编译期注入，对齐 GitHub Release 命名）。
const PLATFORM: &str = env!("PLATFORM");

/// 闭包迭代上限。变量链远超此深度属于病态配置，止步即可。
const MAX_ROUNDS: usize = 8;

/// 变量表：名字 → 替换值。
pub type VarTable = BTreeMap<String, String>;

/// CLI 根目录的变量名，与覆盖根目录的环境变量同名。
pub const HOME_VAR: &str = "FCBYK_HOME";

/// 当前别名文件所在目录的变量名。
///
/// 它没法进 `build_builtin_table`：同一份内置表会被所有文件共用，
/// 而这个值逐文件不同，由扫描阶段克隆一份局部表再注入。
pub const FILE_DIR_VAR: &str = "file_dir";

/// 别名文件自身 stem 的变量名（`tool.byk.json` → `tool`；匿名 `.byk.json` → `@`）。
pub const FILE_STEM_VAR: &str = "file_stem";

/// 别名文件专属依赖目录的变量名（`<文件所在目录>/.byk_deps/<stem>`）。
pub const DEPS_DIR_VAR: &str = "deps_dir";

/// 专属目录里 venv 的 `bin`（Windows 是 `Scripts`）目录变量名。
pub const DEPS_PIP_BIN_VAR: &str = "deps_pip_bin";

/// 专属目录里 `node_modules/.bin` 的变量名。
pub const DEPS_NPM_BIN_VAR: &str = "deps_npm_bin";

/// 跨平台 Python 命令名：Unix 是 `python3`，Windows 是 `python`。
pub const PYTHON_VAR: &str = "python";

/// 建 venv 的成品命令（`python -m venv '<deps_dir>/.venv'`）。
pub const PY_VENV_INIT_VAR: &str = "py_venv_init";

/// 初始化专属依赖目录的成品命令（建目录 + 在 `.byk_deps` 容器写 `.gitignore`）。
pub const INIT_DEPS_VAR: &str = "init_deps";

/// 允许被 `--var` 覆盖的内置变量名。
///
/// 路径类（`FCBYK_HOME` 或 `_dir` / `_bin` 结尾）值是绝对路径；命令类不带后缀，
/// 值是可直接放进 `--cmd` 的 shell 文本；`file_stem` 是名字类，
/// 展开为文件自身的 stem，既非路径也非命令。
pub const BUILTIN_NAMES: &[&str] = &[
    HOME_VAR,
    "work_dir",
    FILE_DIR_VAR,
    FILE_STEM_VAR,
    DEPS_DIR_VAR,
    DEPS_PIP_BIN_VAR,
    DEPS_NPM_BIN_VAR,
    PYTHON_VAR,
    PY_VENV_INIT_VAR,
    INIT_DEPS_VAR,
];

/// 禁止在 `--var` 中声明的名字：会遮蔽别名参数占位符。
pub const RESERVED_DECL_NAMES: &[&str] = &["args"];

/// `--var` 声明被拒绝或冻结的原因。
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
        VarIssue::InvalidName(n) => trf!(
            "variable '${{{}}}' has an invalid name (expected [A-Za-z_][A-Za-z0-9_]*), ignored",
            "变量 '${{{}}}' 名称无效（应为 [A-Za-z_][A-Za-z0-9_]*），已忽略",
            n
        ),
        VarIssue::Reserved(n) => trf!(
            "variable '${{{}}}' collides with an alias placeholder, declaration ignored",
            "变量 '${{{}}}' 与别名占位符重名，声明已忽略",
            n
        ),
        VarIssue::SelfReference(n) => trf!(
            "variable '${{{}}}' references itself and cannot be resolved, left as-is",
            "变量 '${{{}}}' 引用了自身，无法解析，保持原样",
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
/// 放与文件无关的内置变量：`FCBYK_HOME`（byk 的资源根，默认 `~/.fcbyk`，不是二进制目录）、
/// `work_dir`（调用 byk 时的进程工作目录，不受别名 `--cwd` 影响）与 `python`；
/// 其余按文件位置注入。
pub fn build_builtin_table(byk_root: &Path, work_dir: &Path) -> VarTable {
    let mut table = VarTable::new();
    table.insert(
        HOME_VAR.to_string(),
        byk_root.to_string_lossy().into_owned(),
    );
    table.insert(
        "work_dir".to_string(),
        work_dir.to_string_lossy().into_owned(),
    );
    table.insert(
        PYTHON_VAR.to_string(),
        deps_dir::python_command().to_string(),
    );
    table
}

/// 注入逐文件变量：`file_dir`、`file_stem` 与从文件位置推导的依赖地址；非 `*.byk.json` 只有 `file_dir`。
pub(crate) fn inject_file_vars(vars: &mut VarTable, path: &Path) {
    vars.insert(FILE_DIR_VAR.to_string(), dir_of(path));
    let Some(stem) = deps_dir::file_stem(path) else {
        return;
    };
    vars.insert(FILE_STEM_VAR.to_string(), stem);
    let Some(deps) = deps_dir::deps_dir(path) else {
        return;
    };
    vars.insert(
        DEPS_DIR_VAR.to_string(),
        deps.to_string_lossy().into_owned(),
    );
    vars.insert(
        DEPS_PIP_BIN_VAR.to_string(),
        deps_dir::pip_bin(&deps).to_string_lossy().into_owned(),
    );
    vars.insert(
        DEPS_NPM_BIN_VAR.to_string(),
        deps_dir::npm_bin(&deps).to_string_lossy().into_owned(),
    );
    vars.insert(PY_VENV_INIT_VAR.to_string(), deps_dir::venv_init(&deps));
    vars.insert(INIT_DEPS_VAR.to_string(), deps_dir::init_deps(&deps));
}

/// 单遍展开：只认 `${name}`，命中则替换，其余原样保留。
///
/// `\$` 被视为「交给 shell」的标记：两个字符原样输出，
/// 由 shell 自己做转义（`\${FCBYK_HOME}` 最终打印字面量 `${FCBYK_HOME}`）。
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

/// 从文件根对象提取 `--var` 声明（已按平台解析）。
fn collect_declared(root: &serde_json::Map<String, Value>) -> BTreeMap<String, String> {
    let mut declared = BTreeMap::new();
    if let Some(vars) = root.get("--var").and_then(|v| v.as_object()) {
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

    // 第一遍：内置名覆盖项按内置原值展开，右侧的 ${FCBYK_HOME} 指向内置值。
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

/// 扫描期入口：合并内置变量与 `--var`，对整个文件的字符串值做替换（原地修改）。
///
/// 返回被拒绝或冻结的声明，供调用方提示。
pub fn preprocess_vars(root: &mut Value, builtin: &VarTable) -> Vec<VarIssue> {
    let Some(obj) = root.as_object() else {
        // 根不是对象（单链接的字符串）时没有 `--var` 可收集，
        // 但内置变量仍要展开，否则链接路径里的 `${file_dir}` 会用不上。
        substitute_value(root, builtin);
        return Vec::new();
    };
    let declared = collect_declared(obj);
    let (table, issues) = resolve_table(builtin, &declared);
    substitute_value(root, &table);
    issues
}

/// 文档级展开：内置变量加 `file_dir` 与依赖地址，随后移除顶层 `--var`。
///
/// 文件位置由调用方按被处理文件给出。返回值是声明问题，供调用方提示。
pub fn expand_document(
    value: &mut Value,
    byk_root: &Path,
    work_dir: &Path,
    file_path: &Path,
) -> Vec<VarIssue> {
    let mut vars = build_builtin_table(byk_root, work_dir);
    inject_file_vars(&mut vars, file_path);
    expand_with(value, &vars)
}

/// 文档级展开：只认顶层 `--var`，不注入任何内置变量。
///
/// `${FCBYK_HOME}` / `${work_dir}` / `${file_dir}` 没有值时原样保留；
/// `--var` 里显式声明同名变量仍按普通声明生效。`--var` 展开后同样被移除。
#[cfg(test)]
fn expand_document_without_builtins(value: &mut Value) -> Vec<VarIssue> {
    expand_with(value, &VarTable::new())
}

pub(crate) fn expand_with(value: &mut Value, vars: &VarTable) -> Vec<VarIssue> {
    let issues = preprocess_vars(value, vars);
    if let Some(obj) = value.as_object_mut() {
        obj.remove("--var");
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
        t.insert("FCBYK_HOME".into(), "/home/u/.fcbyk".into());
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
            Path::new("/home/u/.fcbyk"),
            Path::new("/home/u/invoke"),
            Path::new("/home/u/proj/conf.byk.json"),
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
            expand("ls ${FCBYK_HOME}/tools", &builtin()),
            "ls /home/u/.fcbyk/tools"
        );
    }

    #[test]
    fn bare_dollar_passthrough() {
        assert_eq!(expand("echo $byk $HOME", &builtin()), "echo $byk $HOME");
    }

    #[test]
    fn brace_prefix_concatenation() {
        assert_eq!(expand("${FCBYK_HOME}aaa", &builtin()), "/home/u/.fcbykaaa");
    }

    #[test]
    fn escaped_dollar_left_to_shell() {
        // 反斜杠保留，由 shell 处理成字面量
        assert_eq!(
            expand(r"echo \${FCBYK_HOME}", &builtin()),
            r"echo \${FCBYK_HOME}"
        );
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
            expand("中文${FCBYK_HOME}中文", &builtin()),
            "中文/home/u/.fcbyk中文"
        );
    }

    // ---------- preprocess ----------

    #[test]
    fn substitutes_user_var() {
        let (v, issues) = run(json!({
            "--var": {"VER": "v1.2.0"},
            "run": {"--cmd": "tool --version ${VER}"}
        }));
        assert!(issues.is_empty());
        assert_eq!(v["run"]["--cmd"], json!("tool --version v1.2.0"));
    }

    #[test]
    fn builtin_expands_without_var_field() {
        let (v, issues) = run(json!({"hi": "echo ${FCBYK_HOME}"}));
        assert!(issues.is_empty());
        assert_eq!(v["hi"], json!("echo /home/u/.fcbyk"));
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
        let (v, issues) =
            run(json!({"--var": {"FCBYK_HOME": "/tmp/x"}, "hi": "echo ${FCBYK_HOME}"}));
        assert!(issues.is_empty());
        assert_eq!(v["hi"], json!("echo /tmp/x"));
    }

    #[test]
    fn override_rhs_sees_builtin_value() {
        // 等号右边的 ${FCBYK_HOME} 指内置原值：local FCBYK_HOME = $FCBYK_HOME/tools
        let (v, _) = run(json!({
            "--var": {"FCBYK_HOME": "${FCBYK_HOME}/tools"},
            "hi": "echo ${FCBYK_HOME}"
        }));
        assert_eq!(v["hi"], json!("echo /home/u/.fcbyk/tools"));
    }

    #[test]
    fn other_var_sees_overridden_builtin() {
        let (v, _) = run(json!({
            "--var": {"FCBYK_HOME": "/tmp/x", "T": "${FCBYK_HOME}/t"},
            "hi": "echo ${T}"
        }));
        assert_eq!(v["hi"], json!("echo /tmp/x/t"));
    }

    #[test]
    fn cross_reference_order_independent() {
        // 字母序 A 在前、依赖方向相反，仍应收敛
        let (v, issues) = run(json!({
            "--var": {"A": "1", "B": "${A}/x", "C": "${B}/y"},
            "hi": "echo ${C}"
        }));
        assert!(issues.is_empty());
        assert_eq!(v["hi"], json!("echo 1/x/y"));
    }

    #[test]
    fn self_reference_frozen_and_reported() {
        let (v, issues) = run(json!({"--var": {"A": "${A}x"}, "hi": "echo ${A}"}));
        assert_eq!(issues, vec![VarIssue::SelfReference("A".into())]);
        assert_eq!(v["hi"], json!("echo ${A}x"));
    }

    #[test]
    fn invalid_name_rejected() {
        let (v, issues) = run(json!({
            "--var": {"9bad": "x", "中文": "y"},
            "hi": "echo ${9bad}${中文}"
        }));
        assert!(issues.contains(&VarIssue::InvalidName("9bad".into())));
        assert!(issues.contains(&VarIssue::InvalidName("中文".into())));
        assert_eq!(v["hi"], json!("echo ${9bad}${中文}"));
    }

    #[test]
    fn reserved_name_rejected() {
        let (v, issues) = run(json!({"--var": {"args": "boom"}, "hi": "echo ${args}"}));
        assert_eq!(issues, vec![VarIssue::Reserved("args".into())]);
        assert_eq!(v["hi"], json!("echo ${args}"));
    }

    #[test]
    fn keys_not_substituted() {
        let (v, _) = run(json!({"--var": {"V": "1"}, "${V}": "echo hi"}));
        assert!(v.get("${V}").is_some());
    }

    #[test]
    fn nested_values_substituted() {
        let (v, _) = run(json!({
            "--var": {"V": "1"},
            "g": {"--cmd": "run ${V}", "sub": {"--cmd": "x ${V}"}}
        }));
        assert_eq!(v["g"]["--cmd"], json!("run 1"));
        assert_eq!(v["g"]["sub"]["--cmd"], json!("x 1"));
    }

    #[test]
    fn platform_map_value_resolved() {
        let (v, _) = run(json!({
            "--var": {"BASE": {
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
        let (v, _) = run(json!({"--var": {"X": {"nonexistent": "y"}}, "d": "${X}/t"}));
        assert_eq!(v["d"], json!("${X}/t"));
    }

    #[test]
    fn cycle_terminates() {
        let (v, _) = run(json!({"--var": {"A": "${B}", "B": "${A}"}, "d": "${A}"}));
        assert!(v["d"].is_string());
    }

    #[test]
    fn string_root_expands_builtin() {
        // 链接文件根是字符串，没有 --var，但 ${file_dir} 之类仍要展开
        let (v, issues) = run(json!("${FCBYK_HOME}/x.json"));
        assert!(issues.is_empty());
        assert_eq!(v, json!("/home/u/.fcbyk/x.json"));
    }

    #[test]
    fn expand_document_string_root_expands_without_var() {
        let (v, issues) = expand_doc(json!("${FCBYK_HOME}/bin"));
        assert!(issues.is_empty());
        assert_eq!(v, json!("/home/u/.fcbyk/bin"));
    }

    #[test]
    fn expand_document_injects_deps_vars() {
        let deps = Path::new("/home/u/proj")
            .join(".byk_deps")
            .join("conf")
            .to_string_lossy()
            .into_owned();
        let venv = Path::new(&deps)
            .join(".venv")
            .to_string_lossy()
            .into_owned();
        let bin = if cfg!(windows) { "Scripts" } else { "bin" };
        let pip = Path::new(&venv).join(bin).to_string_lossy().into_owned();
        let python = if cfg!(windows) { "python" } else { "python3" };
        let init = format!("{python} -m venv {}", crate::utils::quote::quote(&venv));

        let (v, issues) = expand_doc(json!({
            "deps": "${deps_dir}",
            "pip": "${deps_pip_bin}",
            "init": "${py_venv_init}",
            "init_deps": "${init_deps}",
            "stem": "${file_stem}"
        }));
        assert!(issues.is_empty());
        assert_eq!(v["deps"], json!(deps));
        assert_eq!(v["pip"], json!(pip));
        assert_eq!(v["init"], json!(init));
        assert_eq!(v["init_deps"], json!(deps_dir::init_deps(Path::new(&deps))));
        assert_eq!(v["stem"], json!("conf"));
    }

    #[test]
    fn inject_file_vars_skips_non_alias_files() {
        let mut vars = build_builtin_table(Path::new("/r/.fcbyk"), Path::new("/r/proj"));
        inject_file_vars(&mut vars, Path::new("/r/proj/run.json"));

        assert_eq!(vars[FILE_DIR_VAR], "/r/proj");
        assert!(!vars.contains_key(FILE_STEM_VAR));
        assert!(!vars.contains_key(DEPS_DIR_VAR));
        assert!(!vars.contains_key(DEPS_PIP_BIN_VAR));
        assert!(!vars.contains_key(DEPS_NPM_BIN_VAR));
        assert!(!vars.contains_key(PY_VENV_INIT_VAR));
        assert!(!vars.contains_key(INIT_DEPS_VAR));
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
            "--var": {"P": "X", "Q": "${P}/y"},
            "a": "${Q}",
            "b": "${FCBYK_HOME} ${work_dir} ${file_dir} ${nope}",
        }));
        assert!(issues.is_empty());
        assert_eq!(v["a"], json!("X/y"));
        assert_eq!(
            v["b"],
            json!("${FCBYK_HOME} ${work_dir} ${file_dir} ${nope}")
        );
        assert!(v.get("--var").is_none());
    }

    #[test]
    fn without_builtins_builtin_name_is_an_ordinary_var() {
        let (v, issues) = expand_doc_without_builtins(json!({
            "--var": {"FCBYK_HOME": "/custom"},
            "a": "${FCBYK_HOME}/x"
        }));
        assert!(issues.is_empty());
        assert_eq!(v["a"], json!("/custom/x"));
    }

    #[test]
    fn without_builtins_still_reports_var_issues() {
        let (v, issues) =
            expand_doc_without_builtins(json!({"--var": {"A": "${A}x"}, "a": "${A}"}));
        assert_eq!(issues, vec![VarIssue::SelfReference("A".into())]);
        assert_eq!(v["a"], json!("${A}x"));
    }

    #[test]
    fn expand_document_non_object_root_expands_and_preserves_scalars() {
        let (v, issues) = expand_doc(json!("${FCBYK_HOME}/x"));
        assert!(issues.is_empty());
        assert_eq!(v, json!("/home/u/.fcbyk/x"));

        let (v, issues) = expand_doc(json!(42));
        assert!(issues.is_empty());
        assert_eq!(v, json!(42));
    }

    #[test]
    fn shell_vars_passthrough() {
        let (v, issues) = run(json!({"run": {"--cmd": "echo $HOME ${HOME}"}}));
        assert!(issues.is_empty());
        assert_eq!(v["run"]["--cmd"], json!("echo $HOME ${HOME}"));
    }

    #[test]
    fn paths_array_substituted() {
        let (v, _) = run(json!({"--paths": ["${FCBYK_HOME}/bin"], "b": "make"}));
        assert_eq!(v["--paths"][0], json!("/home/u/.fcbyk/bin"));
    }

    #[test]
    fn build_builtin_table_values() {
        let t = build_builtin_table(&PathBuf::from("/r/.fcbyk"), &PathBuf::from("/r/proj"));
        assert_eq!(t["FCBYK_HOME"], "/r/.fcbyk");
        assert_eq!(t["work_dir"], "/r/proj");
        assert_eq!(
            t[PYTHON_VAR],
            if cfg!(windows) { "python" } else { "python3" }
        );
        // 逐文件变量不在共享表里
        assert_eq!(t.len(), 3);
        assert!(!t.contains_key("file_dir"));
        assert!(!t.contains_key(DEPS_DIR_VAR));
    }

    #[test]
    fn builtin_names_are_paths_commands_or_names() {
        for name in BUILTIN_NAMES {
            assert!(
                *name == HOME_VAR
                    || name.ends_with("_dir")
                    || name.ends_with("_bin")
                    || *name == PYTHON_VAR
                    || *name == PY_VENV_INIT_VAR
                    || *name == INIT_DEPS_VAR
                    || *name == FILE_STEM_VAR,
                "{name} should be a directory, command, or name variable"
            );
        }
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
