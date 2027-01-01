//! 把多个 AliasFile 并集合并成一棵 MergedConfig 树，并支持路径收集与查找。
//!
//! 文件之间没有优先级：叶子被重复定义时记为冲突，分组子节点取并集。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::scan::scan_alias_files;
use crate::model::PathLayout;
use crate::model::{AliasFile, Description, MergedConfig, MergedNode, Mode, ResolvedAlias, Scope};
use crate::resolve::{
    Diagnostic, DiagnosticReport, Level, apply_inherited, build_builtin_table, is_alias_value,
    parse_paths, parse_private, to_alias_definition, to_alias_value,
};
use crate::utils::path::canonical;

/// 深度合并上下文，打包所有跨递归传递的参数。
#[derive(Copy, Clone)]
struct MergeContext<'a> {
    file_key: &'a str,
    source_path: Option<&'a Path>,
    inherited_cwd: Option<&'a str>,
    inherited_mode: Option<Mode>,
    inherited_private: bool,
    inherited_paths: &'a [String],
}

/// 将 source 深度合并进 target。
///
/// 同一层可以同时有 alias（`--cmd` 叶子命令）和 children（嵌套分组）：
/// string 或含 `--` 元数据的 object 落到 alias，其余 object 递归进 children。
fn deep_merge_dict(
    target: &mut MergedConfig,
    source: &serde_json::Map<String, serde_json::Value>,
    ctx: &MergeContext,
) {
    // 提取当前分组的 --cwd / --mode，子级覆盖父级
    let group_cwd = source
        .get("--cwd")
        .and_then(|v| v.as_str())
        .or(ctx.inherited_cwd);
    let group_mode = source
        .get("--mode")
        .map(Mode::from_json)
        .or(ctx.inherited_mode);
    // private 与 mode 一样逐层继承；子级显式写 false 可重新暴露
    let group_private = source
        .get("--private")
        .map(parse_private)
        .unwrap_or(ctx.inherited_private);
    // --paths 是整体覆盖：子级写了（含空数组）就替换父级，不做数组合并。
    // 类型不对时 parse_paths 返回 None，按「没写」继续继承。
    let group_paths: Vec<String> = source
        .get("--paths")
        .and_then(parse_paths)
        .unwrap_or_else(|| ctx.inherited_paths.to_vec());

    for (key, val) in source {
        if crate::resolve::is_metadata_key(key) {
            continue;
        }

        // 节点自己的 --private 优先于分组继承值；字符串节点只能随继承
        let node_private = match val {
            serde_json::Value::Object(inner) => inner
                .get("--private")
                .map(parse_private)
                .unwrap_or(group_private),
            _ => group_private,
        };

        if is_alias_value(val) {
            // 别名对象里的 --paths 优先于分组继承值；空数组同样覆盖
            let alias_paths: Vec<String> = val
                .as_object()
                .and_then(|inner| inner.get("--paths"))
                .and_then(parse_paths)
                .unwrap_or_else(|| group_paths.clone());

            let alias_val = to_alias_value(val);
            if let Some(av) = alias_val {
                if !node_private {
                    let av = apply_inherited(av, group_cwd, group_mode);
                    let definition = to_alias_definition(&av);
                    let entry = target.entry(key.clone()).or_default();
                    entry.alias = Some(ResolvedAlias {
                        definition,
                        source: ctx.file_key.to_string(),
                        source_path: ctx.source_path.map(|p| p.to_path_buf()),
                        paths: alias_paths.clone(),
                        untrusted: false,
                    });
                }

                if let serde_json::Value::Object(inner) = val {
                    deep_merge_dict(
                        &mut target.entry(key.clone()).or_default().children,
                        inner,
                        &MergeContext {
                            inherited_cwd: group_cwd,
                            inherited_mode: group_mode,
                            inherited_private: node_private,
                            inherited_paths: &alias_paths,
                            ..*ctx
                        },
                    );
                }
            }
        } else if let serde_json::Value::Object(inner) = val {
            let entry = target.entry(key.clone()).or_default();
            // 分组级 --desc 只描述本组，不继承给子别名；有则写入，无则保留已有值。
            if let Some(desc) = inner.get("--desc").and_then(Description::from_json) {
                entry.description = Some(desc);
            }
            deep_merge_dict(
                &mut entry.children,
                inner,
                &MergeContext {
                    inherited_cwd: group_cwd,
                    inherited_mode: group_mode,
                    inherited_private: node_private,
                    inherited_paths: &group_paths,
                    ..*ctx
                },
            );
        }
    }
}

/// 把文件并集合并进公共命名空间；`--private` 子树在合并阶段跳过。
///
/// 每个文件先剪掉 private 与没有可执行别名的空节点，再逐层并入公共树：
/// 分组子节点取并集，同一叶子被两个文件定义时标记冲突。
pub(crate) fn build_merged_aliases(files: &[AliasFile]) -> MergedConfig {
    let mut merged: MergedConfig = HashMap::new();
    for f in files {
        // 不可信文件默认强制全局 --private：整份文件不进合并空间，子级 --private: false 也无法重新暴露
        if f.untrusted {
            continue;
        }
        let ctx = MergeContext {
            file_key: &f.key,
            source_path: Some(f.path.as_path()),
            inherited_cwd: f.inherited_cwd.as_deref(),
            inherited_mode: f.inherited_mode,
            inherited_private: f.inherited_private,
            inherited_paths: &f.inherited_paths,
        };

        let mut tree: MergedConfig = HashMap::new();
        deep_merge_dict(&mut tree, &f.aliases, &ctx);
        prune_empty(&mut tree);
        merge_tree(&mut merged, &tree, &f.key);
    }
    prune_empty(&mut merged);
    merged
}

/// 把一个文件的剪枝结果并进公共树；分组取并集，叶子重复即冲突。
fn merge_tree(target: &mut MergedConfig, incoming: &MergedConfig, file_key: &str) {
    for (key, node) in incoming {
        merge_node(target.entry(key.clone()).or_default(), node, file_key);
    }
}

fn merge_node(target: &mut MergedNode, incoming: &MergedNode, file_key: &str) {
    let had_alias = target.alias.is_some();
    let had_children = !target.children.is_empty();

    if !target.sources.iter().any(|source| source == file_key) {
        target.sources.push(file_key.to_string());
    }
    // 只要被第二个文件贡献过，分组描述就不再代表唯一来源。
    if target.sources.len() > 1 {
        target.description = None;
    } else if target.description.is_none() {
        target.description = incoming.description.clone();
    }

    if incoming.alias.is_some() {
        if had_alias || had_children {
            target.conflicted = true;
        }
        if target.alias.is_none() {
            target.alias = incoming.alias.clone();
        }
    }

    if !incoming.children.is_empty() {
        if had_alias {
            target.conflicted = true;
        }
        merge_tree(&mut target.children, &incoming.children, file_key);
    }
}

/// 私有子树可能整段被跳过，只留下空节点；剪掉它们，
/// 免得补全把不可调用的名字当成顶层候选暴露出来。
fn prune_empty(nodes: &mut MergedConfig) {
    nodes.retain(|_, node| {
        prune_empty(&mut node.children);
        node.alias.is_some() || !node.children.is_empty()
    });
}

/// 一次只扫描的结果：文件列表与诊断报告，不含合并树。
pub struct ScannedAliases {
    pub files: Vec<AliasFile>,
    pub report: DiagnosticReport,
}

/// 一次完整扫描的结果：合并树与诊断报告。
pub struct LoadedAliases {
    pub merged: MergedConfig,
    pub report: DiagnosticReport,
}

/// 扫描当前目录与默认域，只返回合并配置。
///
/// 每次调用都重新扫描：几十个文件的扫描以毫秒计，不值得为此维护缓存状态。
pub fn load_merged(layout: &PathLayout) -> MergedConfig {
    load_merged_aliases_report(layout).merged
}

/// 同 [`load_merged`]，但保留扫描诊断供 banner 与 `check` 使用。
pub fn load_merged_aliases_report(layout: &PathLayout) -> LoadedAliases {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    load_report_at(layout, &cwd)
}

/// 指定工作目录的 [`load_merged_aliases_report`]，供需要隔离 cwd 的测试使用。
#[cfg(test)]
pub(crate) fn load_merged_aliases_report_at(layout: &PathLayout, cwd: &Path) -> LoadedAliases {
    load_report_at(layout, cwd)
}

/// 只扫描不合并：`check` 与文件作用域补全只需要文件与诊断。
///
/// 这里连不参与合并的域一起扫——`check` 要能发现那些文件写错了，
/// 哪怕它们只能通过 `work@file key` 调用。
pub fn load_scanned_aliases(layout: &PathLayout) -> ScannedAliases {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    scan_at(layout, &cwd, true)
}

/// 指定工作目录加载（测试与需要显式 cwd 的调用方使用）。
#[cfg(test)]
pub(crate) fn load_merged_aliases_at(
    layout: &PathLayout,
    cwd: &Path,
) -> (MergedConfig, Vec<AliasFile>) {
    let scanned = scan_at(layout, cwd, false);
    let merged = merge_at(&scanned.files);
    (merged, scanned.files)
}

/// `all` 为假时只扫参与合并的域（执行路径）；为真时连不参与的一起扫（检查路径）。
fn scan_at(layout: &PathLayout, cwd: &Path, all: bool) -> ScannedAliases {
    // 内置变量在扫描期展开：FCBYK_HOME / work_dir 固定，file_dir 由扫描阶段逐文件注入
    let vars = build_builtin_table(&layout.root_dir, cwd);
    let mut scans = Vec::new();
    // 锁开启时 work@ 整体退出合并空间；`all`（检查路径）仍要扫到它。
    if all || !layout.config().lock_enabled() {
        scans.push(scan_alias_files(cwd, &Scope::Work, &vars));
    }
    scans.push(scan_alias_files(&layout.alias_dir(), &Scope::Alias, &vars));

    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut seen_diagnostics: HashSet<(PathBuf, Level, String)> = HashSet::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut files: Vec<AliasFile> = Vec::new();

    // 同一批文件可能被扫两次（例如 cwd 恰好是某个域的根），诊断按规范化路径去重。
    for scan in scans {
        for path in &scan.seen {
            seen_paths.insert(canonical(path));
        }
        for diagnostic in scan.diagnostics {
            let key = (
                canonical(&diagnostic.path),
                diagnostic.level,
                diagnostic.message.clone(),
            );
            if seen_diagnostics.insert(key) {
                diagnostics.push(diagnostic);
            }
        }
        files.extend(scan.files);
    }
    diagnostics.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.level.cmp(&b.level))
            .then(a.message.cmp(&b.message))
    });
    // 合并结果与顺序无关，但列文件/补全的展示要保持固定顺序。
    files.sort_by(|a, b| a.key.cmp(&b.key));

    ScannedAliases {
        files,
        report: DiagnosticReport {
            scanned: seen_paths.len(),
            items: diagnostics,
        },
    }
}

fn load_report_at(layout: &PathLayout, cwd: &Path) -> LoadedAliases {
    let scanned = scan_at(layout, cwd, false);
    LoadedAliases {
        merged: merge_at(&scanned.files),
        report: scanned.report,
    }
}

/// 合并入口：一份内容可能以多个身份被扫到（cwd 就是域根，或链接文件指向 cwd 里的文件），
/// 合并只做一次，否则同一条别名会被误判成「多个文件定义」。
fn merge_at(files: &[AliasFile]) -> MergedConfig {
    build_merged_aliases(&dedupe_by_source(files))
}

/// `AliasFile.path` 已是链接目标，规范化后相同即同一份内容；身份优先保留 `work`，
/// 其余按 key 顺序取第一个（扫描结果已按 key 排好）。
fn dedupe_by_source(files: &[AliasFile]) -> Vec<AliasFile> {
    let work_sources: HashSet<PathBuf> = files
        .iter()
        .filter(|file| matches!(file.scope, Scope::Work))
        .map(|file| canonical(&file.path))
        .collect();

    let mut seen: HashSet<PathBuf> = HashSet::new();
    files
        .iter()
        .filter(|file| {
            let source = canonical(&file.path);
            // 同源的 work 身份已占位：这个别名只留给文件地址，不参与合并。
            if !matches!(file.scope, Scope::Work) && work_sources.contains(&source) {
                return false;
            }
            seen.insert(source)
        })
        .cloned()
        .collect()
}

/// 收集合并配置中所有可执行别名路径（空格分隔，供补全与建议使用）。
pub fn collect_merged_paths(merged: &MergedConfig, prefix: &str) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for (key, node) in merged {
        let cur = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{} {}", prefix, key)
        };
        if node.alias.is_some() {
            result.push(cur.clone());
        }
        if !node.children.is_empty() {
            result.extend(collect_merged_paths(&node.children, &cur));
        }
    }
    result
}

/// 沿空格段贪心下钻合并树的落点：命中的别名、消费的寻址段与剩余参数。
pub struct MergedPathHit<'a> {
    pub resolved: &'a ResolvedAlias,
    /// 从输入开头消费掉的寻址段（不含剩余参数）。
    pub consumed: Vec<String>,
    /// 未参与寻址、需透传给命令的参数段。
    pub remaining: Vec<String>,
}

/// 合并空间下钻的结果。
pub enum MergedResolution<'a> {
    Hit(MergedPathHit<'a>),
    /// 消费到的节点冲突；后续 token 不再解析。
    Conflict {
        path: String,
        sources: Vec<String>,
    },
    NotFound,
}

/// 沿空格段贪心下钻合并树，最长前缀匹配、遇叶子即停。
///
/// 每消费一段就先检查该节点是否冲突；冲突立即返回，不再看后面的 token。
/// 落在普通叶子上即停（该段起全是参数）；找不到段或参数耗尽仍停在分组上返回 `NotFound`。
pub fn resolve_merged_path<'a>(
    merged: &'a MergedConfig,
    tokens: &[String],
) -> MergedResolution<'a> {
    let mut cursor: &'a MergedConfig = merged;
    let mut consumed: Vec<String> = Vec::new();

    for (i, token) in tokens.iter().enumerate() {
        let Some(node) = cursor.get(token) else {
            return MergedResolution::NotFound;
        };
        consumed.push(token.clone());

        if node.conflicted {
            let mut sources = node.sources.clone();
            sources.sort();
            sources.dedup();
            return MergedResolution::Conflict {
                path: consumed.join("."),
                sources,
            };
        }

        if let Some(resolved) = node.alias.as_ref() {
            return MergedResolution::Hit(MergedPathHit {
                resolved,
                consumed,
                remaining: tokens[i + 1..].to_vec(),
            });
        }

        cursor = &node.children;
    }

    MergedResolution::NotFound
}

/// 沿空格段下钻合并树，最终停在「纯分组」（无别名、有子节点）时返回该分组。
pub struct MergedGroupHit<'a> {
    pub node: &'a MergedNode,
    /// 从输入开头消费掉的寻址段（不含剩余参数）。
    pub consumed: Vec<String>,
}

/// 与 [`resolve_merged_path`] 同一套下钻规则，但只在落点为纯分组时返回结果；
/// 叶子或找不到段都返回 `None`，由调用方按叶子执行或报未命中处理。
pub fn resolve_merged_group<'a>(
    merged: &'a MergedConfig,
    tokens: &[String],
) -> Option<MergedGroupHit<'a>> {
    let mut cursor: &'a MergedConfig = merged;
    let mut current_node: Option<&'a MergedNode> = None;
    let mut consumed: Vec<String> = Vec::new();

    for token in tokens {
        // 与 resolve_merged_path 一致：遇叶子即停，叶子不是分组。
        if current_node.and_then(|node| node.alias.as_ref()).is_some() {
            return None;
        }
        let node = cursor.get(token)?;
        consumed.push(token.clone());
        current_node = Some(node);
        cursor = &node.children;
    }

    match current_node {
        Some(node) if node.alias.is_none() && !node.children.is_empty() => {
            Some(MergedGroupHit { node, consumed })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AliasValue, MergedNode};
    use crate::resolve::render_command;
    use std::fs;

    /// 构造一个 root/alias 布局，返回 (临时目录, 布局, 工作目录)
    fn project() -> (tempfile::TempDir, PathLayout, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let alias_dir = tmp.path().join("alias");
        let cwd = tmp.path().join("proj");
        fs::create_dir_all(&alias_dir).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        let layout = PathLayout::from_dirs(tmp.path().to_path_buf(), alias_dir);
        (tmp, layout, cwd)
    }

    fn make_alias(cmd: &str) -> ResolvedAlias {
        ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Str(cmd.into())),
            source: "work@test".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        }
    }

    fn tokens(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// 链接文件就是一个 JSON 字符串标量。交给 serde_json 拼串，Windows 路径的
    /// 反斜杠才会被正确转义。
    fn link_file(target: &Path) -> String {
        serde_json::to_string(&target.to_string_lossy()).unwrap()
    }

    fn resolved<'a>(merged: &'a MergedConfig, path: &[&str]) -> Option<&'a ResolvedAlias> {
        match resolve_merged_path(merged, &tokens(path)) {
            MergedResolution::Hit(hit) => Some(hit.resolved),
            _ => None,
        }
    }

    fn conflict_of(merged: &MergedConfig, path: &[&str]) -> Option<(String, Vec<String>)> {
        match resolve_merged_path(merged, &tokens(path)) {
            MergedResolution::Conflict { path, sources } => Some((path, sources)),
            _ => None,
        }
    }

    #[test]
    fn paths_empty_config() {
        let merged: MergedConfig = HashMap::new();
        assert!(collect_merged_paths(&merged, "").is_empty());
    }

    #[test]
    fn paths_single_leaf() {
        let mut merged: MergedConfig = HashMap::new();
        let node = MergedNode {
            alias: Some(make_alias("cmd")),
            ..Default::default()
        };
        merged.insert("greet".into(), node);

        let result = collect_merged_paths(&merged, "");
        assert_eq!(result, vec!["greet"]);
    }

    #[test]
    fn paths_nested() {
        let mut merged: MergedConfig = HashMap::new();
        let child = MergedNode {
            alias: Some(make_alias("child_cmd")),
            ..Default::default()
        };
        let mut parent = MergedNode::default();
        parent.children.insert("sub".into(), child);
        merged.insert("ns".into(), parent);

        let mut result = collect_merged_paths(&merged, "");
        result.sort();
        assert_eq!(result, vec!["ns sub"]);
    }

    #[test]
    fn paths_intermediate_node_with_alias() {
        let mut merged: MergedConfig = HashMap::new();
        let child = MergedNode {
            alias: Some(make_alias("sub_cmd")),
            ..Default::default()
        };
        let mut parent = MergedNode {
            alias: Some(make_alias("parent_cmd")),
            ..Default::default()
        };
        parent.children.insert("sub".into(), child);
        merged.insert("ns".into(), parent);

        let mut result = collect_merged_paths(&merged, "");
        result.sort();
        assert_eq!(result, vec!["ns", "ns sub"]);
    }

    #[test]
    fn paths_with_prefix() {
        let mut merged: MergedConfig = HashMap::new();
        let node = MergedNode {
            alias: Some(make_alias("cmd")),
            ..Default::default()
        };
        merged.insert("leaf".into(), node);

        let result = collect_merged_paths(&merged, "root");
        assert_eq!(result, vec!["root leaf"]);
    }

    #[test]
    fn paths_node_without_alias_but_with_children() {
        let mut merged: MergedConfig = HashMap::new();
        let child = MergedNode {
            alias: Some(make_alias("leaf_cmd")),
            ..Default::default()
        };
        let mut parent = MergedNode::default();
        // parent 没有 alias，只有 children
        parent.children.insert("leaf".into(), child);
        merged.insert("group".into(), parent);

        let result = collect_merged_paths(&merged, "");
        // "group" 本身没有 alias，不出现；"group leaf" 有
        assert_eq!(result, vec!["group leaf"]);
    }

    #[test]
    fn resolve_path_single_leaf() {
        let mut merged: MergedConfig = HashMap::new();
        merged.insert(
            "greet".into(),
            MergedNode {
                alias: Some(make_alias("echo hello")),
                ..Default::default()
            },
        );

        let MergedResolution::Hit(hit) = resolve_merged_path(&merged, &tokens(&["greet"])) else {
            panic!("expected a hit");
        };
        assert_eq!(
            render_command(&hit.resolved.definition.command),
            "echo hello"
        );
        assert_eq!(hit.consumed, tokens(&["greet"]));
        assert!(hit.remaining.is_empty());
    }

    #[test]
    fn resolve_path_nested_descends() {
        let mut merged: MergedConfig = HashMap::new();
        let child = MergedNode {
            alias: Some(make_alias("nested_cmd")),
            ..Default::default()
        };
        let mut parent = MergedNode::default();
        parent.children.insert("build".into(), child);
        merged.insert("dev".into(), parent);

        let MergedResolution::Hit(hit) = resolve_merged_path(&merged, &tokens(&["dev", "build"]))
        else {
            panic!("expected a hit");
        };
        assert_eq!(
            render_command(&hit.resolved.definition.command),
            "nested_cmd"
        );
        assert_eq!(hit.consumed, tokens(&["dev", "build"]));
        assert!(hit.remaining.is_empty());
    }

    #[test]
    fn resolve_path_stops_at_leaf_with_remaining() {
        let mut merged: MergedConfig = HashMap::new();
        let child = MergedNode {
            alias: Some(make_alias("build_cmd")),
            ..Default::default()
        };
        let mut parent = MergedNode::default();
        parent.children.insert("build".into(), child);
        merged.insert("dev".into(), parent);

        let MergedResolution::Hit(hit) =
            resolve_merged_path(&merged, &tokens(&["dev", "build", "foo", "bar"]))
        else {
            panic!("expected a hit");
        };
        assert_eq!(
            render_command(&hit.resolved.definition.command),
            "build_cmd"
        );
        assert_eq!(hit.consumed, tokens(&["dev", "build"]));
        assert_eq!(hit.remaining, tokens(&["foo", "bar"]));
    }

    #[test]
    fn resolve_path_group_not_executable() {
        let mut merged: MergedConfig = HashMap::new();
        let child = MergedNode {
            alias: Some(make_alias("leaf_cmd")),
            ..Default::default()
        };
        let mut parent = MergedNode::default();
        parent.children.insert("leaf".into(), child);
        merged.insert("group".into(), parent);

        assert!(matches!(
            resolve_merged_path(&merged, &tokens(&["group"])),
            MergedResolution::NotFound
        ));
    }

    #[test]
    fn resolve_path_not_found() {
        let merged: MergedConfig = HashMap::new();
        assert!(matches!(
            resolve_merged_path(&merged, &tokens(&["nope"])),
            MergedResolution::NotFound
        ));
    }

    #[test]
    fn resolve_path_empty_tokens() {
        let mut merged: MergedConfig = HashMap::new();
        merged.insert(
            "greet".into(),
            MergedNode {
                alias: Some(make_alias("echo hello")),
                ..Default::default()
            },
        );

        assert!(matches!(
            resolve_merged_path(&merged, &[]),
            MergedResolution::NotFound
        ));
    }

    #[test]
    fn inherited_paths_flows_to_resolved_alias() {
        let mut aliases = serde_json::Map::new();
        aliases.insert(
            "build".into(),
            serde_json::Value::String("make build".into()),
        );
        let files = vec![AliasFile {
            key: "work@test".into(),
            scope: Scope::Work,
            aliases,
            path: PathBuf::from("/fake/test.byk.json"),
            inherited_cwd: None,
            inherited_mode: None,
            inherited_private: false,
            inherited_paths: vec!["./scripts".into(), "~/tools/bin".into()],
            untrusted: false,
        }];
        let merged = build_merged_aliases(&files);
        let resolved = resolved(&merged, &["build"]).unwrap();
        assert_eq!(resolved.paths, vec!["./scripts", "~/tools/bin"]);
    }

    #[test]
    fn inherited_paths_empty_by_default() {
        let mut aliases = serde_json::Map::new();
        aliases.insert(
            "build".into(),
            serde_json::Value::String("make build".into()),
        );
        let files = vec![AliasFile {
            key: "work@test".into(),
            scope: Scope::Work,
            aliases,
            path: PathBuf::from("/fake/test.byk.json"),
            inherited_cwd: None,
            inherited_mode: None,
            inherited_private: false,
            inherited_paths: Vec::new(),
            untrusted: false,
        }];
        let merged = build_merged_aliases(&files);
        let resolved = resolved(&merged, &["build"]).unwrap();
        assert!(resolved.paths.is_empty());
    }

    #[test]
    fn group_paths_override_file_level_without_merging() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "--paths": ["./file"],
                "top": "echo top",
                "g": { "--paths": ["./group"], "a": "echo a" }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert_eq!(resolved(&merged, &["top"]).unwrap().paths, vec!["./file"]);
        assert_eq!(
            resolved(&merged, &["g", "a"]).unwrap().paths,
            vec!["./group"]
        );
    }

    #[test]
    fn alias_paths_override_group_without_merging() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "--paths": ["./file"],
                "g": {
                    "--paths": ["./group"],
                    "own": { "--cmd": "echo own", "--paths": ["./own"] },
                    "inherit": "echo inherit"
                }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert_eq!(
            resolved(&merged, &["g", "own"]).unwrap().paths,
            vec!["./own"]
        );
        assert_eq!(
            resolved(&merged, &["g", "inherit"]).unwrap().paths,
            vec!["./group"]
        );
    }

    #[test]
    fn empty_alias_paths_clears_inherited() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "--paths": ["./file"],
                "g": {
                    "--paths": ["./group"],
                    "system": { "--cmd": "python", "--paths": [] }
                }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(
            resolved(&merged, &["g", "system"])
                .unwrap()
                .paths
                .is_empty()
        );
    }

    #[test]
    fn invalid_group_paths_fall_back_to_inherited() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "--paths": ["./file"],
                "g": { "--paths": "./typo", "a": "echo a" }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert_eq!(
            resolved(&merged, &["g", "a"]).unwrap().paths,
            vec!["./file"]
        );
    }

    #[test]
    fn invalid_alias_paths_fall_back_to_group() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "g": {
                    "--paths": ["./group"],
                    "a": { "--cmd": "echo a", "--paths": 42 }
                }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert_eq!(
            resolved(&merged, &["g", "a"]).unwrap().paths,
            vec!["./group"]
        );
    }

    #[test]
    fn group_alias_paths_apply_to_its_children() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "g": {
                    "--cmd": "echo g",
                    "--paths": ["./g"],
                    "c": "echo c"
                }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        // 叶子互斥：--cmd 与子节点并存 → --cmd 被忽略，g 降级为纯分组。
        assert!(resolved(&merged, &["g"]).is_none());
        assert_eq!(resolved(&merged, &["g", "c"]).unwrap().paths, vec!["./g"]);
    }

    #[test]
    fn group_description_is_retained_on_the_group_node() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "win": {
                    "--desc": "创建软链接，需要管理员权限",
                    "创建目录": "cmd /c mkdir"
                }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        let node = merged.get("win").unwrap();
        assert_eq!(
            node.description.as_ref().and_then(Description::text),
            Some("创建软链接，需要管理员权限")
        );
        // 描述只落在分组节点上，不继承给叶子别名
        assert!(resolved(&merged, &["win", "创建目录"]).is_some());
    }

    #[test]
    fn the_same_leaf_from_two_files_is_a_conflict() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": "echo alias"}"#,
        )
        .unwrap();
        fs::write(cwd.join("p.byk.json"), r#"{"dev": "echo local"}"#).unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        let (path, sources) = conflict_of(&merged, &["dev"]).expect("同名叶子应冲突");
        assert_eq!(path, "dev");
        assert_eq!(sources, vec!["alias@g", "work@p"]);
    }

    #[test]
    fn a_conflict_stops_before_later_tokens() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"aaa": {"bbb": "echo alias"}}"#,
        )
        .unwrap();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{"aaa": {"bbb": "echo local", "ccc": "echo ccc"}}"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        let (path, sources) =
            conflict_of(&merged, &["aaa", "bbb", "ccc", "ddd"]).expect("bbb 应冲突");
        assert_eq!(path, "aaa.bbb");
        assert_eq!(sources, vec!["alias@g", "work@p"]);
    }

    #[test]
    fn a_leaf_and_a_group_at_the_same_path_conflict() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(cwd.join("p.byk.json"), r#"{"dev": "echo local"}"#).unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        let node = merged.get("dev").unwrap();
        assert!(node.alias.is_some() && !node.children.is_empty());
        assert!(node.conflicted);
        let (path, sources) = conflict_of(&merged, &["dev"]).expect("叶子与分组同名应冲突");
        assert_eq!(path, "dev");
        assert_eq!(sources, vec!["alias@g", "work@p"]);
    }

    #[test]
    fn group_description_is_dropped_when_multiple_files_contribute() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"--desc": "别名组", "build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(cwd.join("p.byk.json"), r#"{"dev": {"test": "echo test"}}"#).unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        let node = merged.get("dev").unwrap();
        assert_eq!(node.description, None);
        assert!(!node.conflicted, "分组并集不是冲突");
        assert!(resolved(&merged, &["dev", "build"]).is_some());
        assert!(resolved(&merged, &["dev", "test"]).is_some());
    }

    #[test]
    fn a_metadata_only_group_does_not_count_as_a_merge() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"--desc": "别名组", "build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(cwd.join("p.byk.json"), r#"{"dev": {"--cwd": "."}}"#).unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert_eq!(
            merged
                .get("dev")
                .unwrap()
                .description
                .as_ref()
                .and_then(Description::text),
            Some("别名组")
        );
    }

    #[test]
    fn private_file_skips_merge_but_stays_scannable() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": "echo alias"}"#,
        )
        .unwrap();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{"--private": true, "dev": "echo local"}"#,
        )
        .unwrap();

        let (merged, files) = load_merged_aliases_at(&layout, &cwd);
        let resolved = resolved(&merged, &["dev"]).unwrap();
        assert_eq!(resolved.source, "alias@g", "private 文件不应参与合并");
        assert!(files.iter().any(|f| f.key == "work@p"));
    }

    #[test]
    fn private_group_hides_subtree_and_child_can_reexpose() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{
                "open": "echo open",
                "group": {
                    "--private": true,
                    "hidden": "echo hidden",
                    "shown": { "--private": false, "deep": "echo deep" }
                }
            }"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(resolved(&merged, &["open"]).is_some());
        assert!(resolved(&merged, &["group", "hidden"]).is_none());
        assert!(resolved(&merged, &["group", "shown", "deep"]).is_some());
    }

    #[test]
    fn private_alias_hides_only_itself() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{"hidden": { "--cmd": "echo hidden", "--private": true }, "open": "echo open"}"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(resolved(&merged, &["hidden"]).is_none());
        assert!(!merged.contains_key("hidden"), "私有节点不应残留在合并树里");
        assert!(resolved(&merged, &["open"]).is_some());
    }

    #[test]
    fn fully_private_file_leaves_no_merged_nodes() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{"--private": true, "hidden": "echo hidden", "group": {"deep": "echo deep"}}"#,
        )
        .unwrap();

        let (merged, files) = load_merged_aliases_at(&layout, &cwd);
        assert!(merged.is_empty(), "整份 private 文件的合并树应为空");
        assert!(files.iter().any(|f| f.key == "work@p"));
    }

    #[test]
    fn top_level_groups_merge_children_from_every_file() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(cwd.join("p.byk.json"), r#"{"dev": {"test": "echo test"}}"#).unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(resolved(&merged, &["dev", "test"]).is_some());
        assert!(
            resolved(&merged, &["dev", "build"]).is_some(),
            "分组子节点应取并集，而不是整棵替换"
        );
    }

    #[test]
    fn a_metadata_only_top_level_key_does_not_shadow() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(cwd.join("p.byk.json"), r#"{"dev": {"--cwd": "."}}"#).unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(
            resolved(&merged, &["dev", "build"]).is_some(),
            "剪枝后没有可执行别名的顶层 key 不参与合并"
        );
    }

    #[test]
    fn a_private_top_level_key_does_not_shadow() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{"dev": {"--private": true, "test": "echo test"}}"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(
            resolved(&merged, &["dev", "build"]).is_some(),
            "整段 private 剪掉后不参与合并"
        );
    }

    #[test]
    fn a_reexposed_subtree_merges_with_other_files() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("g.byk.json"),
            r#"{"dev": {"build": "echo build"}}"#,
        )
        .unwrap();
        fs::write(
            cwd.join("p.byk.json"),
            r#"{"dev": {"--private": true, "shown": {"--private": false, "test": "echo test"}}}"#,
        )
        .unwrap();

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(resolved(&merged, &["dev", "shown", "test"]).is_some());
        assert!(
            resolved(&merged, &["dev", "build"]).is_some(),
            "重新暴露的部分与其他文件的子节点取并集"
        );
    }

    #[test]
    fn alias_dir_as_cwd_merges_once_via_work_identity() {
        let tmp = tempfile::tempdir().unwrap();
        let alias_dir = tmp.path().to_path_buf();
        fs::write(alias_dir.join("f.byk.json"), r#"{"hi": "echo hi"}"#).unwrap();

        let layout = PathLayout::from_dirs(tmp.path().to_path_buf(), alias_dir.clone());
        let (merged, files) = load_merged_aliases_at(&layout, &alias_dir);

        // 两个身份都保留：work@f 与 alias@f 都能通过 `work@file key` 调用同一个文件
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|f| f.key == "work@f"));
        assert!(files.iter().any(|f| f.key == "alias@f"));

        // 合并只发生一次，统一保留 work 身份
        let resolved = resolved(&merged, &["hi"]).unwrap();
        assert_eq!(resolved.source, "work@f");
    }

    #[test]
    fn a_link_file_and_its_target_merge_once() {
        let (_tmp, layout, cwd) = project();
        // cwd 的匿名文件是 work@；域里的链接文件指向它，内容只有一份。
        let target = cwd.join(".byk.json");
        fs::write(&target, r#"{"sprout": "echo sprout"}"#).unwrap();
        fs::write(
            layout.alias_dir().join("sprout.byk.json"),
            link_file(&target),
        )
        .unwrap();

        let (merged, files) = load_merged_aliases_at(&layout, &cwd);

        // 两个身份都在，`alias@sprout sprout` 依然可达
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|f| f.key == "alias@sprout"));
        assert!(files.iter().any(|f| f.key == "work@"));

        // 但同一份内容不参与两次合并，因此不构成冲突
        let resolved = resolved(&merged, &["sprout"]).expect("同一份内容不应冲突");
        assert_eq!(resolved.source, "work@");
    }

    #[test]
    fn alias_dir_as_cwd_with_a_link_inside_merges_once() {
        let tmp = tempfile::tempdir().unwrap();
        let alias_dir = tmp.path().to_path_buf();
        let target = alias_dir.join("target.byk.json");
        fs::write(&target, r#"{"hi": "echo hi"}"#).unwrap();
        fs::write(alias_dir.join("link.byk.json"), link_file(&target)).unwrap();

        let layout = PathLayout::from_dirs(tmp.path().to_path_buf(), alias_dir.clone());
        let (merged, files) = load_merged_aliases_at(&layout, &alias_dir);

        // 一份内容扫出四个身份（work@ / alias@ × target / link），合并只做一次；
        // 同源的多个 work 身份按 key 顺序取第一个。
        assert_eq!(files.len(), 4);
        let resolved = resolved(&merged, &["hi"]).expect("同一份内容不应冲突");
        assert_eq!(resolved.source, "work@link");
    }

    #[test]
    fn two_links_to_the_same_target_merge_once() {
        let (tmp, layout, cwd) = project();
        let target = tmp.path().join("shared.byk.json");
        fs::write(&target, r#"{"build": "echo build"}"#).unwrap();
        for name in ["a", "b"] {
            fs::write(
                layout.alias_dir().join(format!("{}.byk.json", name)),
                link_file(&target),
            )
            .unwrap();
        }

        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        let resolved = resolved(&merged, &["build"]).expect("同一目标的两个链接不应冲突");
        assert_eq!(resolved.source, "alias@a");
    }

    #[test]
    fn untrusted_file_stays_out_of_merged_space() {
        let (_tmp, layout, cwd) = project();
        fs::write(
            layout.alias_dir().join("bad.byk.json"),
            r#"{"--untrust": true, "run": "echo bad"}"#,
        )
        .unwrap();
        fs::write(
            layout.alias_dir().join("bad2.byk.json"),
            r#"{"--untrust": true, "group": {"--private": false, "run": "echo bad"}}"#,
        )
        .unwrap();
        let (merged, _) = load_merged_aliases_at(&layout, &cwd);
        assert!(resolved(&merged, &["run"]).is_none());
        assert!(resolved(&merged, &["group", "run"]).is_none());
        assert!(merged.is_empty());
    }
}
