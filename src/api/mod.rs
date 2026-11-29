//! `byk __api__`：面向程序的只读接口，不执行命令、不写磁盘，可任意频率调用。
//!
//! 形式为 `byk __api__ <request> [args...]`，结果走 stdout，错误走 stderr 并以非零码退出。
//! 不出现于 `byk -h`。

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::completion;
use crate::deps;
use crate::execution;
use crate::filecmd::io::path as file_path;
use crate::filecmd::spec as file_spec;
use crate::model::build_file_key;
use crate::model::{Mode, PathLayout};
use crate::resolve;
use crate::resolve::{Level, describe_issue, expand_document, expand_document_without_builtins};
use crate::utils::json;
use crate::utils::path::{canonical, dir_of};

/// expand 请求的 `deps_dir` 注入：目标得是别名文件（`*.byk.json`），
/// 是全局的注入 `~/.byk/deps/global@<stem>`，局部的注入它自己项目里的 `.byk/deps/work@<stem>`。
fn deps_dir_for_expand(target: &Path, layout: &PathLayout) -> Option<String> {
    let stem = target
        .file_name()?
        .to_str()?
        .strip_suffix(".byk.json")?
        .to_string();
    let parent = dir_of(target);
    let is_global = canonical(Path::new(&parent)) == canonical(&layout.alias_dir);
    let key = build_file_key(&stem, is_global);
    Some(deps::deps_dir_var(
        &key,
        is_global,
        Path::new(&parent),
        &layout.root_dir,
    ))
}

/// 全部请求；无参调用 `byk __api__` 时原样输出。
const REQUESTS: &[RequestInfo] = &[
    RequestInfo {
        name: "completion",
        args: "<shell>",
        description: "print the shell registration script (zsh|bash|fish|powershell)",
    },
    RequestInfo {
        name: "complete",
        args: "[--with-descriptions] [--after-space] <words...>",
        description: "print completion candidates; the flags add descriptions and mark the cursor after a space",
    },
    RequestInfo {
        name: "resolve",
        args: "<key> [args...]",
        description: "resolve an alias to its final command without executing",
    },
    RequestInfo {
        name: "paths",
        args: "[name]",
        description: "print CLI paths and alias file locations as JSON; with <name>, print only that path (root|alias|workdir)",
    },
    RequestInfo {
        name: "file",
        args: "<file-key> | --list",
        description: "resolve an alias file key (work@name / global@name) to its path, or list every alias file with --list",
    },
    RequestInfo {
        name: "expand",
        args: "[--no-builtins] <path>",
        description: "expand file-level $var in a JSON file without alias validation; --no-builtins leaves byk_dir/work_dir/file_dir/python/deps_dir/deps_pip_bin/deps_npm_bin unset",
    },
    RequestInfo {
        name: "check",
        args: "",
        description: "print scan diagnostics as JSON; problems do not change the exit code",
    },
];

/// `paths <name>` 可取的键，顺序即错误提示里的顺序。
/// `PathsResponse` 的字段必须与它保持一致。
const PATH_NAMES: &[&str] = &["root", "alias", "workdir"];

#[derive(Serialize)]
struct RequestInfo {
    name: &'static str,
    args: &'static str,
    description: &'static str,
}

#[derive(Serialize)]
struct RequestList {
    version: &'static str,
    requests: &'static [RequestInfo],
}

/// `__api__ resolve` 的返回体：别名解析后的完整信息，供编辑器/插件直接执行。
#[derive(Serialize)]
struct ResolveResponse {
    key: String,
    source: String,
    #[serde(rename = "sourcePath")]
    source_path: Option<PathBuf>,
    command: String,
    cwd: PathBuf,
    paths: Vec<String>,
    /// 执行方式：`normal` / `interactive` / `silent`
    mode: &'static str,
    /// `mode == "interactive"` 的派生布尔。保留它是为了版本错配时的安全：
    /// 只认 `mode` 的旧插件读到 `null` 会把交互别名直接执行、跳过确认。
    interactive: bool,
    description: Option<String>,
}

/// `__api__ check` 的返回体：扫描诊断，供编辑器直接映射到问题面板。
///
/// 发现问题的请求本身依然成功（退出码 0）：调用方读 `items`，不必把
/// “有问题”与“请求失败”两种非零混在一起。
#[derive(Serialize)]
struct CheckResponse {
    scanned: usize,
    errors: usize,
    warnings: usize,
    items: Vec<CheckItem>,
}

#[derive(Serialize)]
struct CheckItem {
    level: &'static str,
    path: String,
    message: String,
}

/// `__api__ paths` 的返回体：byk 实际使用的目录与本次扫描到的别名文件。
///
/// 与 `--paths` 共用同一份 `PathLayout` 和文件名枚举，区别只在形状：
/// `--paths` 给人看（带标签和空行），这份 JSON 只给程序解析。
#[derive(Serialize)]
struct PathsResponse {
    root: PathBuf,
    alias: PathBuf,
    workdir: PathBuf,
    /// 两处目录下的别名文件绝对路径，先全局后本地，各自按 key 排序；
    /// 同一目录兼作两种作用域时只出现一次。需要 key / scope / dir 时用 `file --list`。
    #[serde(rename = "aliasFiles")]
    alias_files: Vec<PathBuf>,
}

/// `__api__ file` 的返回体：单个别名文件的位置信息。
#[derive(Serialize)]
struct AliasFileInfo {
    key: String,
    scope: &'static str,
    path: PathBuf,
    dir: PathBuf,
}

/// `__api__ file --list` 的返回体：全部别名文件的位置信息。
#[derive(Serialize)]
struct FilesResponse {
    files: Vec<AliasFileInfo>,
}

/// 只按文件名枚举两处目录；不解析内容，坏文件与链接文件照样列出。
/// 先全局后本地，各自按 key 排序。
fn alias_files(layout: &PathLayout, workdir: &Path) -> Vec<AliasFileInfo> {
    let mut files = Vec::new();
    for (key, path) in resolve::list_alias_files(&layout.alias_dir, true) {
        files.push(alias_file_info(
            key,
            file_spec::FileScope::Global.as_str(),
            path,
        ));
    }
    for (key, path) in resolve::list_alias_files(workdir, false) {
        files.push(alias_file_info(
            key,
            file_spec::FileScope::Work.as_str(),
            path,
        ));
    }
    files
}

fn alias_file_info(key: String, scope: &'static str, path: PathBuf) -> AliasFileInfo {
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    AliasFileInfo {
        key,
        scope,
        path,
        dir,
    }
}

/// `aliasFiles` 只要文件清单：同一目录兼作两种作用域时只保留先出现的全局路径。
///
/// `file --list` 不去重 —— `work@` / `global@` 是两个不同的地址身份。
fn alias_file_paths(layout: &PathLayout, workdir: &Path) -> Vec<PathBuf> {
    let mut seen: HashSet<(PathBuf, OsString)> = HashSet::new();
    alias_files(layout, workdir)
        .into_iter()
        .map(|file| file.path)
        .filter(|path| {
            // 目录身份用规范化路径比较，HOME 本身是符号链接时两种拼写也能认出来；
            // 文件名保持原样，两个不同的链接仍算两个文件。
            let identity = (
                path.parent().map(canonical).unwrap_or_default(),
                path.file_name()
                    .map(|name| name.to_os_string())
                    .unwrap_or_default(),
            );
            seen.insert(identity)
        })
        .collect()
}

fn current_workdir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// `paths <name>` 的键名到目录映射，与 JSON 字段一一对应。
fn path_for(name: &str, layout: &PathLayout) -> Option<PathBuf> {
    match name {
        "root" => Some(layout.root_dir.clone()),
        "alias" => Some(layout.alias_dir.clone()),
        "workdir" => Some(current_workdir()),
        _ => None,
    }
}

pub fn dispatch(args: &[String], layout: &PathLayout) {
    match args.first().map(String::as_str) {
        Some("completion") => {
            let shell = match args.get(1) {
                Some(s) => s,
                None => fail("completion", "missing <shell> (zsh|bash|fish|powershell)"),
            };
            completion::generate(shell);
        }
        Some("complete") => {
            let mut with_descriptions = false;
            let mut after_space = false;
            let mut words = &args[1..];
            while let Some((flag, rest)) = words.split_first() {
                match flag.as_str() {
                    "--with-descriptions" => with_descriptions = true,
                    "--after-space" => after_space = true,
                    _ => break,
                }
                words = rest;
            }

            if after_space {
                // 末尾补空词 = 光标在空格后；5.1 传不了空参数，只能由调用方声明
                let mut words = words.to_vec();
                words.push(String::new());
                completion::complete(&words, layout, with_descriptions);
            } else {
                completion::complete(words, layout, with_descriptions);
            }
        }
        Some("resolve") => {
            let key = match args.get(1) {
                Some(s) if !s.is_empty() => s,
                _ => fail("resolve", "missing <key>"),
            };
            let command_args = &args[2..];

            // 文件命令不是别名：只读接口绝不能执行或创建文件
            if file_spec::claims(key, command_args) {
                fail("resolve", &format!("not an alias (file command): {}", key));
            }

            let resolved = match resolve::lookup(layout, key) {
                Ok(hit) => hit.resolved,
                Err(failure) => fail("resolve", &describe_lookup_failure(key, failure)),
            };

            let rc: execution::ResolvedCommand = execution::prepare(&resolved, command_args);

            let response = ResolveResponse {
                key: key.to_string(),
                source: resolved.source.clone(),
                source_path: resolved.source_path.clone(),
                command: rc.command,
                cwd: rc.cwd,
                paths: rc.paths,
                mode: rc.mode.as_str(),
                interactive: rc.mode == Mode::Interactive,
                description: rc.description,
            };

            println!(
                "{}",
                json::pretty(&response).unwrap_or_else(|_| "{}".to_string())
            );
        }
        Some("check") => {
            if args.len() > 1 {
                fail("check", "takes no arguments");
            }

            let scanned = resolve::load_scanned_aliases(layout);
            let report = &scanned.report;
            let response = CheckResponse {
                scanned: report.scanned,
                errors: report.error_count(),
                warnings: report.warning_count(),
                items: report
                    .items
                    .iter()
                    .map(|item| CheckItem {
                        level: match item.level {
                            Level::Error => "error",
                            Level::Warning => "warning",
                        },
                        path: item.path.to_string_lossy().into_owned(),
                        message: item.message.clone(),
                    })
                    .collect(),
            };

            println!(
                "{}",
                json::pretty(&response).unwrap_or_else(|_| "{}".to_string())
            );
        }
        Some("paths") => match args.get(1) {
            // 不带名字：整份 JSON，一次拿全
            None => {
                let workdir = current_workdir();
                let payload = PathsResponse {
                    root: layout.root_dir.clone(),
                    alias: layout.alias_dir.clone(),
                    alias_files: alias_file_paths(layout, &workdir),
                    workdir,
                };
                println!(
                    "{}",
                    json::pretty(&payload).unwrap_or_else(|_| "{}".to_string())
                );
            }
            // 带名字：只打印那一个值的裸字符串，不引号、不转义，直接进 `$(...)`
            Some(name) => {
                if args.len() > 2 {
                    fail("paths", "too many arguments (expected [name])");
                }
                match path_for(name, layout) {
                    Some(path) => println!("{}", path.display()),
                    None => fail(
                        "paths",
                        &format!(
                            "unknown name {:?} (expected one of: {})",
                            name,
                            PATH_NAMES.join(", ")
                        ),
                    ),
                }
            }
        },
        Some("file") => match args.get(1).map(String::as_str) {
            Some("--list") => {
                if args.len() > 2 {
                    fail("file", "too many arguments (expected --list)");
                }
                let workdir = current_workdir();
                let payload = FilesResponse {
                    files: alias_files(layout, &workdir),
                };
                println!(
                    "{}",
                    json::pretty(&payload).unwrap_or_else(|_| "{}".to_string())
                );
            }
            Some(option) if option.starts_with('-') => fail(
                "file",
                &format!("unknown option {:?} (expected --list)", option),
            ),
            Some(key) if !key.is_empty() => {
                if args.len() > 2 {
                    fail("file", "too many arguments (expected <file-key>)");
                }
                let address = match file_path::address_for_key(key, layout) {
                    Ok(address) => address,
                    Err(message) => fail("file", &message),
                };
                let payload =
                    alias_file_info(key.to_string(), address.scope.as_str(), address.path);
                println!(
                    "{}",
                    json::pretty(&payload).unwrap_or_else(|_| "{}".to_string())
                );
            }
            _ => fail("file", "missing <file-key> (or use --list)"),
        },
        Some("expand") => {
            let (no_builtins, path) = match args.get(1).map(String::as_str) {
                Some("--no-builtins") => (true, args.get(2)),
                Some(_) => (false, args.get(1)),
                None => (false, None),
            };
            if args.len() > if no_builtins { 3 } else { 2 } {
                fail(
                    "expand",
                    "too many arguments (expected [--no-builtins] <path>)",
                );
            }
            let raw = match path {
                Some(path) if !path.is_empty() => path,
                _ => fail("expand", "missing <path>"),
            };

            let cwd = current_workdir();
            let target = if Path::new(raw).is_absolute() {
                PathBuf::from(raw)
            } else {
                cwd.join(raw)
            };

            let metadata = match fs::metadata(&target) {
                Ok(metadata) => metadata,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    fail("expand", &format!("file not found: {}", target.display()))
                }
                Err(e) => fail(
                    "expand",
                    &format!("failed to inspect {}: {}", target.display(), e),
                ),
            };
            if metadata.is_dir() {
                fail(
                    "expand",
                    &format!("refusing to read directory: {}", target.display()),
                );
            }
            if !metadata.is_file() {
                fail(
                    "expand",
                    &format!("not a regular file: {}", target.display()),
                );
            }

            let content = match fs::read(&target) {
                Ok(content) => content,
                Err(e) => fail(
                    "expand",
                    &format!("failed to read {}: {}", target.display(), e),
                ),
            };
            let mut value: serde_json::Value = match serde_json::from_slice(&content) {
                Ok(value) => value,
                Err(e) => fail(
                    "expand",
                    &format!("invalid JSON in {}: {}", target.display(), e),
                ),
            };

            let issues = if no_builtins {
                expand_document_without_builtins(&mut value)
            } else {
                // 读取沿用原路径（保留系统对符号链接的解析），file_dir 取真实目录，
                // 顺带消掉用户输入里的 `.` / `..`
                let file_dir = target
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(canonical)
                    .map(|parent| parent.to_string_lossy().into_owned())
                    .unwrap_or_else(|| dir_of(&target));

                // deps_dir 只在目标确实是全局别名文件时注入，与扫描语义一致
                let deps_dir = deps_dir_for_expand(&target, layout);

                expand_document(
                    &mut value,
                    &layout.root_dir,
                    &cwd,
                    &file_dir,
                    deps_dir.as_deref(),
                )
            };

            for issue in issues {
                eprintln!(
                    "Warning: {} in {}",
                    describe_issue(&issue),
                    target.display()
                );
            }

            match json::pretty(&value) {
                Ok(output) => println!("{}", output),
                Err(e) => fail("expand", &format!("failed to render JSON: {}", e)),
            }
        }
        Some(other) => {
            eprintln!("__api__: unknown request {:?}", other);
            eprintln!("  Run `byk __api__` to list available requests.");
            std::process::exit(1);
        }
        None => {
            let payload = RequestList {
                version: env!("CARGO_PKG_VERSION"),
                requests: REQUESTS,
            };
            println!(
                "{}",
                json::pretty(&payload).unwrap_or_else(|_| "{}".to_string())
            );
        }
    }
}

/// 把查找失败转成 `resolve` 的稳定错误文案；建议列表只属于终端交互。
fn describe_lookup_failure(key: &str, failure: resolve::LookupFailure) -> String {
    match failure {
        resolve::LookupFailure::FileNotFound { file_key } => {
            format!("alias file not found: {}", file_key)
        }
        resolve::LookupFailure::FileUnavailable { file_key, reason } => {
            format!("alias file cannot be loaded: {}: {}", file_key, reason)
        }
        resolve::LookupFailure::ReservedField {
            file_key,
            alias_key,
        } => format!(
            "not an alias (reserved $ field): {}.{}",
            file_key, alias_key
        ),
        resolve::LookupFailure::KeyNotFound { .. }
        | resolve::LookupFailure::AliasNotFound { .. } => {
            format!("alias not found: {}", key)
        }
    }
}

fn fail(request: &str, message: &str) -> ! {
    eprintln!("__api__ {}: {}", request, message);
    std::process::exit(1);
}
