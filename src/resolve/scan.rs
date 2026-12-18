//! 文件扫描：扫描目录下的 *.byk.yml 文件并解析为 AliasFile。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::i18n::{tr, trf};
use crate::model::{AliasFile, Mode, Scope};
use crate::model::{alias_file_name, alias_stem, build_file_key};
use crate::resolve::{
    Diagnostic, Level, VarTable, describe_issue, filter_invalid_keys, inject_file_vars,
    is_valid_clone, is_valid_private, normalize_command_arrays, parse_paths, parse_private,
    preprocess_vars, validate_filename,
};
use crate::utils::path::{canonical, expand_home};

use super::validate::{push_doc_diagnostic, validate_aliases, warn_invalid_modes};

/// 一次目录扫描的结果：成功解析的文件、诊断、以及实际检查过的候选文件。
#[derive(Debug, Default)]
pub(crate) struct ScanResult {
    pub files: Vec<AliasFile>,
    pub diagnostics: Vec<Diagnostic>,
    pub seen: Vec<PathBuf>,
}

enum CandidateKind {
    File,
    Symlink,
}

/// 目录项是否是别名文件候选：普通文件，或指向文件的符号链接。
///
/// 断链也是候选：名字合法、地址成立，只是内容不可用，交给诊断报告。
fn candidate_kind(path: &Path) -> Option<CandidateKind> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if metadata.file_type().is_symlink() {
        Some(CandidateKind::Symlink)
    } else if metadata.is_file() {
        Some(CandidateKind::File)
    } else {
        None
    }
}

fn symlink_problem(path: &Path) -> Option<String> {
    match fs::metadata(path) {
        Ok(target) if target.is_file() => None,
        Ok(_) => Some(
            tr!(
                "symlink target is not a regular file",
                "符号链接目标不是普通文件"
            )
            .to_string(),
        ),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let target = fs::read_link(path)
                .map(|target| target.display().to_string())
                .unwrap_or_else(|_| "unknown".to_string());
            Some(trf!(
                "broken symlink: target does not exist: {}",
                "断开的符号链接：目标不存在：{}",
                target
            ))
        }
        Err(e) => Some(trf!(
            "cannot read symlink target: {}",
            "无法读取符号链接目标：{}",
            e
        )),
    }
}

pub(crate) fn scan_alias_files(dir: &Path, scope: &Scope, vars: &VarTable) -> ScanResult {
    // 本地文件默认参与合并——进目录就能 `byk <key>`。
    // 只想给本文件用（仅 `--scope work@file key` 可达）时写 `_private: true`。
    let mut result = ScanResult::default();

    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return result,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(stem) = alias_stem(file_name) else {
            continue;
        };
        let Some(kind) = candidate_kind(&path) else {
            continue;
        };

        result.seen.push(path.clone());

        if !validate_filename(stem) {
            result.diagnostics.push(Diagnostic::error(
                &path,
                trf!(
                    "invalid file name {:?}; use letters, digits, \"-\", \"_\", or CJK ideographs",
                    "文件名 {:?} 无效；只能使用字母、数字、\"-\"、\"_\" 或中日韩汉字",
                    file_name
                ),
            ));
            continue;
        }

        if let CandidateKind::Symlink = kind
            && let Some(reason) = symlink_problem(&path)
        {
            result.diagnostics.push(Diagnostic::error(&path, reason));
            continue;
        }

        if let Some(alias_file) = parse_alias_file(&path, scope, vars, &mut result.diagnostics) {
            result.files.push(alias_file);
        }
    }

    result
}

/// 直接加载单个文件（按文件名 stem），不扫描目录。
///
/// 单文件精确加载只需要目标文件，跳过其余文件的读取、解析与合并。
/// 解析仍走 [`parse_alias_file`]，链接文件、`_var` / `${file_dir}`、继承的
/// `_cwd` / `_mode` / `_paths` 都与扫描路径一致。
pub(crate) fn load_alias_file(
    dir: &Path,
    scope: &Scope,
    stem: &str,
    vars: &VarTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<AliasFile> {
    let path = dir.join(alias_file_name(stem));
    parse_alias_file(&path, scope, vars, diagnostics)
}

/// 只枚举目录里的别名文件，不读取内容。
///
/// 与 [`scan_alias_files`] 的区别：这里只做文件名层面的检查，YAML 损坏、
/// 链接目标缺失之类的文件照样返回。`file` 的地址补全与 `path` 需要知道“文件在哪”，
/// 内容是否可用交给 `check`。返回 `(file key, path)`，按 key 排序。
pub(crate) fn list_alias_files(dir: &Path, scope: &Scope) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            let stem = alias_stem(name)?;
            if !validate_filename(stem) {
                return None;
            }
            match candidate_kind(&path)? {
                CandidateKind::File => {}
                CandidateKind::Symlink => {
                    // 断链仍是一个可寻址的目录项；指向目录的链接才排除。
                    if fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
                        return None;
                    }
                }
            }
            Some((build_file_key(stem, scope), path))
        })
        .collect();

    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

/// 读取一个别名文件：注入它自己的 `file_dir` 与依赖地址，完成变量替换与告警。
///
/// 返回 `(文档, 文件路径)`。链接文件和链接目标都走这里，所以两者的
/// `${file_dir}` 与 `${deps_dir}` 都指向各自的位置。
pub(crate) fn load_document(
    path: &Path,
    vars: &VarTable,
    owner: &Path,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(serde_json::Value, PathBuf), String> {
    let content = fs::read_to_string(path)
        .map_err(|e| trf!("cannot read file: {}", "无法读取文件：{}", e))?;
    let mut data: serde_json::Value = crate::utils::yaml::parse_str(&content)
        .map_err(|e| trf!("invalid YAML: {}", "YAML 无效：{}", e))?;

    // 内置表是全局共用的，file_dir 与依赖地址逐文件不同：克隆一份局部表再注入
    let mut file_vars = vars.clone();
    inject_file_vars(&mut file_vars, path);

    // 变量替换：内置变量与文件 _var 合成一张表，扫描期一次替换完成
    for issue in preprocess_vars(&mut data, &file_vars) {
        push_doc_diagnostic(
            diagnostics,
            Level::Warning,
            owner,
            path,
            describe_issue(&issue),
        );
    }

    warn_invalid_modes(&data, path, owner, diagnostics);

    Ok((data, path.to_path_buf()))
}

/// 根是字符串时跟随链接指针，返回 `(目标文档, 目标路径)`。
///
/// 语义是「放弃自己的身份」：key 与优先级留在链接文件上，内容和相对基准
/// 都来自目标，所以返回的路径会替换 `AliasFile.path`。链深只允许一层，目标是字符串直接报错。
pub(crate) fn follow_link(
    data: serde_json::Value,
    link_path: &Path,
    vars: &VarTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(serde_json::Value, PathBuf)> {
    let serde_json::Value::String(spec) = &data else {
        if data.is_array() {
            diagnostics.push(Diagnostic::error(
                link_path,
                tr!(
                    "link file must be a YAML string, not an array",
                    "链接文件必须是 YAML 字符串，而不是数组"
                ),
            ));
            return None;
        }
        return Some((data, link_path.to_path_buf()));
    };

    let target = resolve_link_path(spec, link_path);
    // 目标是别名文件才有资格被链接；名字合法也挡住了 `..` 造成的命名撞车。
    let Some(stem) = target
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(alias_stem)
    else {
        diagnostics.push(Diagnostic::error(
            link_path,
            trf!(
                "link target must be a *.byk.yml file: {}",
                "链接目标必须是 *.byk.yml 文件：{}",
                target.display()
            ),
        ));
        return None;
    };
    if !validate_filename(stem) {
        diagnostics.push(Diagnostic::error(
            link_path,
            trf!(
                "link target has an invalid file name: {}",
                "链接目标的文件名无效：{}",
                target.display()
            ),
        ));
        return None;
    }
    let (target_data, target_path) = match load_document(&target, vars, link_path, diagnostics) {
        Ok(loaded) => loaded,
        Err(reason) => {
            diagnostics.push(Diagnostic::error(
                link_path,
                trf!(
                    "cannot load link target {}: {}",
                    "无法加载链接目标 {}：{}",
                    target.display(),
                    reason
                ),
            ));
            return None;
        }
    };

    if target_data.is_string() {
        diagnostics.push(Diagnostic::error(
            link_path,
            trf!(
                "link chains are limited to one level; target is another link file: {}",
                "链接最多一层；目标又是链接文件：{}",
                target.display()
            ),
        ));
        return None;
    }

    if !target_data.is_object() {
        diagnostics.push(Diagnostic::error(
            link_path,
            trf!(
                "link target must be a YAML object: {}",
                "链接目标必须是 YAML 对象：{}",
                target.display()
            ),
        ));
        return None;
    }

    Some((target_data, target_path))
}

/// 链接路径：`~` 展开，相对路径按**链接文件所在目录**解析（与调用目录无关）。
fn resolve_link_path(spec: &str, link_path: &Path) -> PathBuf {
    let expanded = expand_home(spec);
    let joined = if expanded.is_relative() {
        link_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(expanded)
    } else {
        expanded
    };
    // 规范化，让 ${file_dir} 和 _cwd 看到的是干净路径而不是一串 ../
    canonical(&joined)
}

/// 解析单个文件；文件名非法、读取失败或 YAML 损坏时静默返回 None。
///
/// 根是对象时按别名文件处理；根是字符串时视为**单链接指针**，转去解析它指向的
/// 文件（见 `follow_link`）。
fn parse_alias_file(
    path: &Path,
    scope: &Scope,
    vars: &VarTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<AliasFile> {
    let name = path.file_name()?.to_str()?;
    let stem = alias_stem(name)?;

    if !validate_filename(stem) {
        return None;
    }

    // 读链接文件本身，再顺着指针（如果有）拿到真正的别名文档；
    let (mut data, source_path) = {
        let (link_data, link_path) = match load_document(path, vars, path, diagnostics) {
            Ok(loaded) => loaded,
            Err(reason) => {
                diagnostics.push(Diagnostic::error(path, reason));
                return None;
            }
        };
        follow_link(link_data, &link_path, vars, diagnostics)?
    };

    let owner = path;
    let doc = source_path.as_path();

    let Some(obj) = data.as_object_mut() else {
        diagnostics.push(Diagnostic::error(
            owner,
            tr!(
                "root must be a YAML object (or a link string)",
                "根节点必须是 YAML 对象（或链接字符串）"
            ),
        ));
        return None;
    };

    // _var 为文件级变量声明（已在变量替换阶段生效），移除避免泄漏为别名
    obj.remove("_var");

    let inherited_cwd = match obj.remove("_cwd") {
        None => None,
        Some(serde_json::Value::String(cwd)) => Some(cwd),
        Some(_) => {
            push_doc_diagnostic(
                diagnostics,
                Level::Warning,
                owner,
                doc,
                tr!(
                    "_cwd must be a string; ignored",
                    "_cwd 必须是字符串；已忽略"
                )
                .to_string(),
            );
            None
        }
    };

    let inherited_mode = obj.remove("_mode").map(|v| Mode::from_json(&v));

    let inherited_private = match obj.remove("_private") {
        None => false,
        Some(raw) if is_valid_private(&raw) => parse_private(&raw),
        Some(raw) => {
            push_doc_diagnostic(
                diagnostics,
                Level::Warning,
                owner,
                doc,
                trf!(
                    "_private must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); {} is treated as false",
                    "_private 必须是布尔值（也接受数字与 true/false/yes/no/on/off/1/0 字符串）；{} 按 false 处理",
                    raw
                ),
            );
            false
        }
    };

    // _clone 只被 `clone` 读取：扫描阶段不消费，校验后移除以免泄漏进别名数据
    if let Some(raw) = obj.remove("_clone")
        && !is_valid_clone(&raw)
    {
        push_doc_diagnostic(
            diagnostics,
            Level::Warning,
            owner,
            doc,
            trf!(
                "_clone must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); {} is treated as true",
                "_clone 必须是布尔值（也接受数字与 true/false/yes/no/on/off/1/0 字符串）；{} 按 true 处理",
                raw
            ),
        );
    }

    let inherited_paths = match obj.remove("_paths") {
        None => Vec::new(),
        Some(raw) => match parse_paths(&raw) {
            Some(paths) => {
                let total = raw.as_array().map(|items| items.len()).unwrap_or(0);
                let dropped = total - paths.len();
                if dropped > 0 {
                    push_doc_diagnostic(
                        diagnostics,
                        Level::Warning,
                        owner,
                        doc,
                        trf!(
                            "_paths contains {} non-string {}; ignored",
                            "_paths 包含 {} 个非字符串{}；已忽略",
                            dropped,
                            if dropped == 1 {
                                tr!("entry", "条目")
                            } else {
                                tr!("entries", "条目")
                            }
                        ),
                    );
                }
                paths
            }
            None => {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Warning,
                    owner,
                    doc,
                    tr!(
                        "_paths must be an array of strings; ignored",
                        "_paths 必须是字符串数组；已忽略"
                    )
                    .to_string(),
                );
                Vec::new()
            }
        },
    };

    let file_key = build_file_key(stem, scope);
    validate_aliases(obj, &file_key, doc, owner, diagnostics);
    normalize_command_arrays(obj);

    let filtered = filter_invalid_keys(obj);

    Some(AliasFile {
        key: file_key,
        scope: scope.clone(),
        aliases: filtered,
        path: source_path,
        inherited_cwd,
        inherited_mode,
        inherited_private,
        inherited_paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_extracted_from_json() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(
            &file,
            r#"{"_paths": ["./scripts", "~/tools/bin"], "build": "make build"}"#,
        )
        .unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].inherited_paths, vec!["./scripts", "~/tools/bin"]);
    }

    #[test]
    fn paths_empty_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"build": "make build"}"#).unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert!(files[0].inherited_paths.is_empty());
    }

    #[test]
    fn paths_filters_non_string_elements() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(
            &file,
            r#"{"_paths": ["./good", 42, null, "./also-good"], "build": "echo"}"#,
        )
        .unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].inherited_paths, vec!["./good", "./also-good"]);
    }

    #[test]
    fn paths_empty_when_not_array() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"_paths": "not-an-array", "build": "echo"}"#).unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert!(files[0].inherited_paths.is_empty());
    }

    #[test]
    fn private_extracted_from_json() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"_private": true, "build": "make"}"#).unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert!(files[0].inherited_private);
        assert!(!files[0].aliases.contains_key("_private"));
    }

    #[test]
    fn private_defaults_to_false() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"build": "make"}"#).unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert!(!files[0].inherited_private);
    }

    #[test]
    fn clone_tag_is_not_leaked_into_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"_clone": false, "build": "make"}"#).unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert!(files[0].aliases.contains_key("build"));
        assert!(!files[0].aliases.contains_key("_clone"));
    }

    #[test]
    fn clone_invalid_value_is_reported_as_treated_true() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"_clone": "ture", "build": "make"}"#).unwrap();
        let result = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new());

        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Warning
                && diagnostic.message.contains(
                    "_clone must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); \"ture\" is treated as true",
                )
        }));
    }

    #[test]
    fn paths_not_leaked_into_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(&file, r#"{"_paths": ["./bin"], "build": "make"}"#).unwrap();
        let files = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new()).files;
        assert_eq!(files.len(), 1);
        assert!(!files[0].aliases.contains_key("_paths"));
    }

    #[test]
    fn scans_only_the_yml_suffix_with_block_yaml() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("ops.byk.yml"),
            "build: echo hi\nweb:\n  deploy: echo d\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("yaml.byk.yaml"), "build: echo yaml\n").unwrap();
        std::fs::write(dir.path().join("old.byk.json"), r#"{"build":"echo json"}"#).unwrap();

        let result = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new());
        assert_eq!(result.seen.len(), 1);
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].key, "work@ops");
        assert_eq!(result.files[0].aliases["build"], "echo hi");
        assert_eq!(result.files[0].aliases["web"]["deploy"], "echo d");

        let listed = list_alias_files(dir.path(), &Scope::Work);
        assert_eq!(
            listed
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            vec!["work@ops"]
        );
    }

    #[test]
    fn list_alias_files_lists_valid_names_without_reading_content() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.byk.yml"), "not json").unwrap();
        std::fs::write(dir.path().join("a.byk.yml"), "{}").unwrap();
        std::fs::write(dir.path().join(".byk.yml"), "{}").unwrap();
        std::fs::write(dir.path().join("bad.name.byk.yml"), "{}").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "{}").unwrap();
        std::fs::create_dir(dir.path().join("nested.byk.yml")).unwrap();

        let files = list_alias_files(dir.path(), &Scope::Work);
        assert_eq!(
            files
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            vec!["work@", "work@a", "work@b"]
        );
    }

    #[test]
    fn list_alias_files_uses_alias_prefix_and_missing_dir_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ops.byk.yml"), "{}").unwrap();

        let files = list_alias_files(dir.path(), &Scope::Named("alias".into()));
        assert_eq!(files[0].0, "alias@ops");
        assert!(
            list_alias_files(
                Path::new("/nonexistent/byk-test-dir"),
                &Scope::Named("alias".into())
            )
            .is_empty()
        );
    }

    #[test]
    fn scan_reports_invalid_file_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("bad.name.byk.yml"), "{}").unwrap();

        let result = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new());

        assert_eq!(result.seen.len(), 1);
        assert!(result.files.is_empty());
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error && diagnostic.message.contains("invalid file name")
        }));
    }

    #[test]
    fn link_rejects_targets_that_are_not_alias_files() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("tool.json"), r#"{"dir": "echo hi"}"#).unwrap();
        std::fs::write(temp.path().join("tools.byk.yml"), r#""tool.json""#).unwrap();

        let result = scan_alias_files(temp.path(), &Scope::Named("alias".into()), &VarTable::new());

        assert!(result.files.is_empty());
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error && diagnostic.message.contains("*.byk.yml")
        }));
    }

    #[cfg(unix)]
    #[test]
    fn scan_reports_and_lists_broken_symlink() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        symlink(
            dir.path().join("missing.byk.yml"),
            dir.path().join("ops.byk.yml"),
        )
        .unwrap();

        let result = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new());
        assert_eq!(result.seen.len(), 1);
        assert!(result.files.is_empty());
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error && diagnostic.message.contains("broken symlink")
        }));

        let files = list_alias_files(dir.path(), &Scope::Work);
        assert_eq!(files[0].0, "work@ops");
    }

    #[test]
    fn command_arrays_join_before_filtering() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.yml");
        std::fs::write(
            &file,
            r#"{
                "_var": {"VER": "1.2.0"},
                "hello": ["echo hello &&", "echo world"],
                "shorthand": "echo plain",
                "meta": {"_cmd": ["tool ${VER} &&", "echo done"], "_desc": "x"},
                "group": {"nested": ["echo {name}", "&& echo tail"]},
                "bad": ["echo ok", 42],
                "empty": [],
                "_paths": ["./bin"]
            }"#,
        )
        .unwrap();
        let result = scan_alias_files(dir.path(), &Scope::Work, &VarTable::new());

        assert_eq!(result.files.len(), 1);
        let aliases = &result.files[0].aliases;
        assert_eq!(
            aliases["hello"],
            serde_json::json!("echo hello && echo world")
        );
        assert_eq!(aliases["shorthand"], serde_json::json!("echo plain"));
        assert_eq!(
            aliases["meta"]["_cmd"],
            serde_json::json!("tool 1.2.0 && echo done")
        );
        assert_eq!(
            aliases["group"]["nested"],
            serde_json::json!("echo {name} && echo tail")
        );
        assert!(!aliases.contains_key("bad"));
        assert!(!aliases.contains_key("empty"));
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error
                && diagnostic
                    .message
                    .contains("array command may contain only strings")
        }));
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error
                && diagnostic
                    .message
                    .contains("array command must not be empty")
        }));
    }
}
