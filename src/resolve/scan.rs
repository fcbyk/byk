//! 文件扫描：扫描目录下的 *.byk.json 文件并解析为 AliasFile。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::i18n::{tr, trf};
use crate::model::build_file_label;
use crate::model::{AliasFile, AliasSource, Mode};
use crate::resolve::{
    Diagnostic, Level, VarTable, describe_issue, filter_invalid_keys, inject_file_vars,
    is_valid_clone, is_valid_private, normalize_command_arrays, parse_paths, parse_private,
    preprocess_vars, validate_filename,
};
use crate::utils::path::{canonical, expand_home};

use super::validate::{
    push_doc_diagnostic, validate_aliases, validate_sequence_aliases, warn_invalid_modes,
};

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

/// 扫描一个来源目录下的 `*.byk.json`；来源只提供目录、标签与去重策略。
pub(crate) fn scan_alias_files(source: &AliasSource, vars: &VarTable) -> ScanResult {
    scan_dir_with(&source.dir, source.label, source.prefer_on_duplicate, vars)
}

/// 只按目录扫描 `*.byk.json`，不携带域或展示标签；`check` 使用。
pub(crate) fn scan_dir_for_check(dir: &Path, vars: &VarTable) -> ScanResult {
    scan_dir_with(dir, "", false, vars)
}

fn scan_dir_with(
    dir: &Path,
    label: &str,
    prefer_on_duplicate: bool,
    vars: &VarTable,
) -> ScanResult {
    // 本地文件默认参与合并——进目录就能 `byk <key>`。
    // 只想给本文件用（仅 `alias.run work@file key` 可达）时写 `--private: true`。
    let mut result = ScanResult::default();

    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return result,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(stem) = file_name.strip_suffix(".byk.json") else {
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

        if let Some(alias_file) = parse_alias_file(
            &path,
            label,
            prefer_on_duplicate,
            vars,
            &mut result.diagnostics,
        ) {
            result.files.push(alias_file);
        }
    }

    result
}

/// 直接加载单个文件（按文件名 stem），不扫描目录。
///
/// 单文件精确加载只需要目标文件，跳过其余文件的读取、解析与合并。
/// 解析仍走 [`parse_alias_file`]，链接文件、`--var` / `${file_dir}`、继承的
/// `--cwd` / `--mode` / `--paths` 都与扫描路径一致。
pub(crate) fn load_alias_file(
    source: &AliasSource,
    stem: &str,
    vars: &VarTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<AliasFile> {
    let path = source.dir.join(format!("{}.byk.json", stem));
    parse_alias_file(
        &path,
        source.label,
        source.prefer_on_duplicate,
        vars,
        diagnostics,
    )
}

/// 目录项是“列名可见”的别名文件时返回文件名 stem。
///
/// 只做文件名与文件类型判定，不读内容；`file` 的地址补全、`path` 与目录列举共用这一份规则。
fn listed_alias_stem(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".byk.json")?;
    if !validate_filename(stem) {
        return None;
    }
    match candidate_kind(path)? {
        CandidateKind::File => {}
        CandidateKind::Symlink => {
            // 断链仍是一个可寻址的目录项；指向目录的链接才排除。
            if fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
                return None;
            }
        }
    }
    Some(stem)
}

/// 只枚举目录里的别名文件，不读取内容。
///
/// 与 [`scan_alias_files`] 的区别：这里只做文件名层面的检查，JSON 损坏、
/// 链接目标缺失之类的文件照样返回。`file` 的地址补全与 `path` 需要知道“文件在哪”，
/// 内容是否可用交给 `check`。返回 `(file label, path)`，按 label 排序。
pub(crate) fn list_alias_files(source: &AliasSource) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(&source.dir) else {
        return Vec::new();
    };

    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let stem = listed_alias_stem(&path)?;
            Some((build_file_label(stem, source.label), path))
        })
        .collect();

    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

/// 列出目标路径所在目录中的别名文件绝对路径，按文件名排序；不读内容。
///
/// 目标是目录就扫它自己，是文件（含指向文件的符号链接）则取它所在的目录；
/// 路径缺失或不是目录/常规文件都报错，而不是静默当作空目录。
/// 返回实际扫描的目录与文件路径。
pub(crate) fn list_alias_paths(target: &Path) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let metadata = fs::metadata(target).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            trf!("path not found: {}", "路径不存在：{}", target.display())
        } else {
            trf!(
                "cannot access path {}: {}",
                "无法访问路径 {}：{}",
                target.display(),
                e
            )
        }
    })?;
    let dir = if metadata.is_dir() {
        target.to_path_buf()
    } else if metadata.is_file() {
        // 取用户给出的路径的父目录：符号链接指向别处文件时，落在链接所在目录。
        target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        return Err(trf!(
            "not a directory: {}",
            "不是目录：{}",
            target.display()
        ));
    };
    let dir = canonical(&dir);

    let entries = fs::read_dir(&dir).map_err(|e| {
        trf!(
            "cannot read directory {}: {}",
            "无法读取目录 {}：{}",
            dir.display(),
            e
        )
    })?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| listed_alias_stem(path).is_some())
        .collect();
    paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok((dir, paths))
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
    let mut data: serde_json::Value =
        serde_json::from_str(&content).map_err(|e| trf!("invalid JSON: {}", "JSON 无效：{}", e))?;

    // 内置表是全局共用的，file_dir 与依赖地址逐文件不同：克隆一份局部表再注入
    let mut file_vars = vars.clone();
    inject_file_vars(&mut file_vars, path);

    // 变量替换：内置变量与文件 --var 合成一张表，扫描期一次替换完成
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
                    "link file must be a JSON string, not an array",
                    "链接文件必须是 JSON 字符串，而不是数组"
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
        .and_then(|name| name.strip_suffix(".byk.json"))
    else {
        diagnostics.push(Diagnostic::error(
            link_path,
            trf!(
                "link target must be a *.byk.json file: {}",
                "链接目标必须是 *.byk.json 文件：{}",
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
                "link target must be a JSON object: {}",
                "链接目标必须是 JSON 对象：{}",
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
    // 规范化，让 ${file_dir} 和 --cwd 看到的是干净路径而不是一串 ../
    canonical(&joined)
}

/// 解析单个文件；文件名非法、读取失败或 JSON 损坏时静默返回 None。
///
/// 根是对象时按别名文件处理；根是字符串时视为**单链接指针**，转去解析它指向的
/// 文件（见 `follow_link`）。
fn parse_alias_file(
    path: &Path,
    label: &str,
    prefer_on_duplicate: bool,
    vars: &VarTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<AliasFile> {
    let name = path.file_name()?.to_str()?;

    let suffix = ".byk.json";
    let stem = name.strip_suffix(suffix)?;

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
                "root must be a JSON object (or a link string)",
                "根节点必须是 JSON 对象（或链接字符串）"
            ),
        ));
        return None;
    };

    // --var 为文件级变量声明（已在变量替换阶段生效），移除避免泄漏为别名
    obj.remove("--var");

    let inherited_cwd = match obj.remove("--cwd") {
        None => None,
        Some(serde_json::Value::String(cwd)) => Some(cwd),
        Some(_) => {
            push_doc_diagnostic(
                diagnostics,
                Level::Warning,
                owner,
                doc,
                tr!(
                    "--cwd must be a string; ignored",
                    "--cwd 必须是字符串；已忽略"
                )
                .to_string(),
            );
            None
        }
    };

    let inherited_mode = obj.remove("--mode").map(|v| Mode::from_json(&v));

    let inherited_private = match obj.remove("--private") {
        None => false,
        Some(raw) if is_valid_private(&raw) => parse_private(&raw),
        Some(raw) => {
            push_doc_diagnostic(
                diagnostics,
                Level::Warning,
                owner,
                doc,
                trf!(
                    "--private must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); {} is treated as false",
                    "--private 必须是布尔值（也接受数字与 true/false/yes/no/on/off/1/0 字符串）；{} 按 false 处理",
                    raw
                ),
            );
            false
        }
    };

    // --clone 只被 `clone` 读取：扫描阶段不消费，校验后移除以免泄漏进别名数据
    if let Some(raw) = obj.remove("--clone")
        && !is_valid_clone(&raw)
    {
        push_doc_diagnostic(
            diagnostics,
            Level::Warning,
            owner,
            doc,
            trf!(
                "--clone must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); {} is treated as true",
                "--clone 必须是布尔值（也接受数字与 true/false/yes/no/on/off/1/0 字符串）；{} 按 true 处理",
                raw
            ),
        );
    }

    let inherited_paths = match obj.remove("--paths") {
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
                            "--paths contains {} non-string {}; ignored",
                            "--paths 包含 {} 个非字符串{}；已忽略",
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
                        "--paths must be an array of strings; ignored",
                        "--paths 必须是字符串数组；已忽略"
                    )
                    .to_string(),
                );
                Vec::new()
            }
        },
    };

    let file_label = build_file_label(stem, label);
    validate_aliases(obj, "", doc, owner, diagnostics);
    normalize_command_arrays(obj);

    let mut filtered = filter_invalid_keys(obj);
    validate_sequence_aliases(&mut filtered, "", doc, owner, diagnostics);

    Some(AliasFile {
        label: file_label,
        prefer_on_duplicate,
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
        let file = dir.path().join("test.byk.json");
        std::fs::write(
            &file,
            r#"{"--paths": ["./scripts", "~/tools/bin"], "build": "make build"}"#,
        )
        .unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].inherited_paths, vec!["./scripts", "~/tools/bin"]);
    }

    #[test]
    fn paths_empty_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"build": "make build"}"#).unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert!(files[0].inherited_paths.is_empty());
    }

    #[test]
    fn paths_filters_non_string_elements() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(
            &file,
            r#"{"--paths": ["./good", 42, null, "./also-good"], "build": "echo"}"#,
        )
        .unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].inherited_paths, vec!["./good", "./also-good"]);
    }

    #[test]
    fn paths_empty_when_not_array() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"--paths": "not-an-array", "build": "echo"}"#).unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert!(files[0].inherited_paths.is_empty());
    }

    #[test]
    fn private_extracted_from_json() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"--private": true, "build": "make"}"#).unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert!(files[0].inherited_private);
        assert!(!files[0].aliases.contains_key("--private"));
    }

    #[test]
    fn private_defaults_to_false() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"build": "make"}"#).unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert!(!files[0].inherited_private);
    }

    #[test]
    fn clone_tag_is_not_leaked_into_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"--clone": false, "build": "make"}"#).unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert!(files[0].aliases.contains_key("build"));
        assert!(!files[0].aliases.contains_key("--clone"));
    }

    #[test]
    fn clone_invalid_value_is_reported_as_treated_true() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"--clone": "ture", "build": "make"}"#).unwrap();
        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );

        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Warning
                && diagnostic.message.contains(
                    "--clone must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); \"ture\" is treated as true",
                )
        }));
    }

    #[test]
    fn paths_not_leaked_into_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(&file, r#"{"--paths": ["./bin"], "build": "make"}"#).unwrap();
        let files = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        )
        .files;
        assert_eq!(files.len(), 1);
        assert!(!files[0].aliases.contains_key("--paths"));
    }

    #[test]
    fn list_alias_files_lists_valid_names_without_reading_content() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.byk.json"), "not json").unwrap();
        std::fs::write(dir.path().join("a.byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join(".byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join("bad.name.byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "{}").unwrap();
        std::fs::create_dir(dir.path().join("nested.byk.json")).unwrap();

        let files = list_alias_files(&AliasSource::work_for_test((dir.path()).to_path_buf()));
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
        std::fs::write(dir.path().join("ops.byk.json"), "{}").unwrap();

        let files = list_alias_files(&AliasSource::alias_for_test((dir.path()).to_path_buf()));
        assert_eq!(files[0].0, "alias@ops");
        assert!(
            list_alias_files(&AliasSource::alias_for_test(
                (Path::new("/nonexistent/byk-test-dir")).to_path_buf()
            ))
            .is_empty()
        );
    }

    #[test]
    fn list_alias_paths_filters_names_and_sorts_by_file_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.byk.json"), "not json").unwrap();
        std::fs::write(dir.path().join("a.byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join(".byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join("bad.name.byk.json"), "{}").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "{}").unwrap();
        std::fs::create_dir(dir.path().join("nested.byk.json")).unwrap();

        let (scanned, paths) = list_alias_paths(dir.path()).unwrap();
        assert_eq!(scanned, canonical(dir.path()));
        let names: Vec<String> = paths
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec![".byk.json", "a.byk.json", "b.byk.json"]);
    }

    #[test]
    fn list_alias_paths_uses_parent_directory_of_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ops.byk.json");
        std::fs::write(&file, "{}").unwrap();
        std::fs::write(dir.path().join("other.byk.json"), "{}").unwrap();

        let (scanned, paths) = list_alias_paths(&file).unwrap();
        let root = canonical(dir.path());
        assert_eq!(scanned, root);
        assert_eq!(
            paths,
            vec![root.join("ops.byk.json"), root.join("other.byk.json")]
        );
    }

    #[test]
    fn list_alias_paths_rejects_missing_path() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert_eq!(
            list_alias_paths(&missing).unwrap_err(),
            format!("path not found: {}", missing.display())
        );
    }

    #[cfg(unix)]
    #[test]
    fn list_alias_paths_uses_symlink_directory_for_a_symlinked_file() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let target = other.path().join("target.json");
        std::fs::write(&target, "{}").unwrap();
        let link = dir.path().join("ops.byk.json");
        symlink(&target, &link).unwrap();

        let root = canonical(dir.path());
        let (scanned, paths) = list_alias_paths(&link).unwrap();
        assert_eq!(scanned, root);
        assert_eq!(paths, vec![root.join("ops.byk.json")]);
    }

    #[test]
    fn scan_reports_invalid_file_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("bad.name.byk.json"), "{}").unwrap();

        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );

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
        std::fs::write(temp.path().join("tools.byk.json"), r#""tool.json""#).unwrap();

        let result = scan_alias_files(
            &AliasSource::alias_for_test((temp.path()).to_path_buf()),
            &VarTable::new(),
        );

        assert!(result.files.is_empty());
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error && diagnostic.message.contains("*.byk.json")
        }));
    }

    #[cfg(unix)]
    #[test]
    fn scan_reports_and_lists_broken_symlink() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        symlink(
            dir.path().join("missing.byk.json"),
            dir.path().join("ops.byk.json"),
        )
        .unwrap();

        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );
        assert_eq!(result.seen.len(), 1);
        assert!(result.files.is_empty());
        assert!(result.diagnostics.iter().any(|diagnostic| {
            diagnostic.level == Level::Error && diagnostic.message.contains("broken symlink")
        }));

        let files = list_alias_files(&AliasSource::work_for_test((dir.path()).to_path_buf()));
        assert_eq!(files[0].0, "work@ops");
    }

    #[test]
    fn command_arrays_join_before_filtering() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(
            &file,
            r#"{
                "--var": {"VER": "1.2.0"},
                "hello": ["echo hello &&", "echo world"],
                "tagged": [0, "echo tagged &&", "echo done"],
                "shorthand": "echo plain",
                "meta": {"--cmd": ["tool ${VER} &&", "echo done"], "--desc": "x"},
                "group": {"nested": ["echo {name}", "&& echo tail"]},
                "bad": ["echo ok", 42],
                "empty": [],
                "--paths": ["./bin"]
            }"#,
        )
        .unwrap();
        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );

        assert_eq!(result.files.len(), 1);
        let aliases = &result.files[0].aliases;
        assert_eq!(
            aliases["hello"],
            serde_json::json!("echo hello && echo world")
        );
        assert_eq!(
            aliases["tagged"],
            serde_json::json!("echo tagged && echo done")
        );
        assert_eq!(aliases["shorthand"], serde_json::json!("echo plain"));
        assert_eq!(
            aliases["meta"]["--cmd"],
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

    #[test]
    fn exec_command_arrays_keep_argv_and_report_bad_modes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(
            &file,
            r#"{
                "run": [1, "cargo", "run"],
                "join": [0, "cargo", "test"],
                "meta": {"--cmd": [1, "cargo", "test"], "--mode": "silent"},
                "badTag": [4, "cargo"],
                "noProgram": [1],
                "noCommand": [0],
                "badArg": [1, "cargo", 1],
                "badJoinArg": [0, "cargo", 1],
                "emptyProgram": [1, ""]
            }"#,
        )
        .unwrap();
        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );

        assert_eq!(result.files.len(), 1);
        let aliases = &result.files[0].aliases;
        assert_eq!(aliases["run"], serde_json::json!([1, "cargo", "run"]));
        assert_eq!(aliases["join"], serde_json::json!("cargo test"));
        assert_eq!(
            aliases["meta"]["--cmd"],
            serde_json::json!([1, "cargo", "test"])
        );
        for key in [
            "badTag",
            "noProgram",
            "noCommand",
            "badArg",
            "badJoinArg",
            "emptyProgram",
        ] {
            assert!(!aliases.contains_key(key), "{key} should be dropped");
        }
        let messages: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        for expected in [
            "unsupported mode 4",
            "needs a program after mode 1",
            "needs a command after mode 0",
            "may contain only strings after mode 1",
            "may contain only strings after mode 0",
            "program must not be empty",
        ] {
            assert!(
                messages.iter().any(|message| message.contains(expected)),
                "missing {expected:?} in {messages:?}"
            );
        }
    }

    #[test]
    fn sequence_aliases_validate_targets_and_reject_nesting() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(
            &file,
            r#"{
                "dev": {
                    "lint": "echo lint",
                    "test": "echo test",
                    "all": [2, "dev.lint", "dev.test"],
                    "metaSeq": {"--cmd": [2, "dev.lint"], "--desc": "seq"},
                    "nested": [2, "dev.all"],
                    "self": [2, "dev.self"],
                    "missing": [2, "dev.nope"],
                    "group": [2, "dev"],
                    "badPath": [2, "dev..lint"],
                    "emptyPath": [2, ""],
                    "metaNested": {"--cmd": [2, "dev.all"]}
                }
            }"#,
        )
        .unwrap();
        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );

        assert_eq!(result.files.len(), 1);
        let aliases = &result.files[0].aliases;
        assert_eq!(
            aliases["dev"]["all"],
            serde_json::json!([2, "dev.lint", "dev.test"])
        );
        assert_eq!(
            aliases["dev"]["metaSeq"]["--cmd"],
            serde_json::json!([2, "dev.lint"])
        );
        for key in [
            "nested",
            "self",
            "missing",
            "group",
            "badPath",
            "emptyPath",
            "metaNested",
        ] {
            assert!(
                !aliases["dev"].as_object().unwrap().contains_key(key),
                "{key} should be dropped"
            );
        }
        let messages: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        for expected in [
            "cannot be another sequence alias",
            "was not found in this file",
            "is not an executable alias",
            "is not a valid alias path",
            "alias path must not be empty",
        ] {
            assert!(
                messages.iter().any(|message| message.contains(expected)),
                "missing {expected:?} in {messages:?}"
            );
        }
    }

    #[test]
    fn relative_sequence_aliases_expand_from_the_containing_group() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.byk.json");
        std::fs::write(
            &file,
            r#"{
                "lint": "echo root lint",
                "rootOnly": "echo root only",
                "root": [3, "lint"],
                "dev": {
                    "lint": "echo lint",
                    "test": "echo test",
                    "all": [3, "lint", "test"],
                    "metaSeq": {"--cmd": [3, "lint"], "--desc": "relative"},
                    "strictMiss": [3, "rootOnly"],
                    "nestedGroup": {"--cmd": [3, "lint"]},
                    "deep": [3, "sub.build"],
                    "sub": {
                        "build": "echo build"
                    }
                }
            }"#,
        )
        .unwrap();
        let result = scan_alias_files(
            &AliasSource::work_for_test((dir.path()).to_path_buf()),
            &VarTable::new(),
        );

        assert_eq!(result.files.len(), 1);
        let aliases = &result.files[0].aliases;
        assert_eq!(aliases["root"], serde_json::json!([2, "lint"]));
        assert_eq!(
            aliases["dev"]["all"],
            serde_json::json!([2, "dev.lint", "dev.test"])
        );
        assert_eq!(
            aliases["dev"]["metaSeq"]["--cmd"],
            serde_json::json!([2, "dev.lint"])
        );
        // 从 dev 看 rootOnly 是根层的绝对目标：严格不回落，必须报错并忽略别名
        assert!(
            !aliases["dev"]
                .as_object()
                .unwrap()
                .contains_key("strictMiss")
        );
        assert_eq!(
            aliases["dev"]["deep"],
            serde_json::json!([2, "dev.sub.build"])
        );
        let messages: Vec<&str> = result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert!(
            messages.iter().any(
                |message| message.contains("dev.rootOnly") && message.contains("was not found")
            ),
            "{messages:?}"
        );
    }
}
