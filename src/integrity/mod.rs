//! 别名文件完整性锁：快照、锁文件校验与差异比较。
//!
//! 锁文件原始字节的哈希记在 `byk.config.json` 的 `lock` 字段里，必须先过这一关
//! 才解析锁文件；文件集合只覆盖已登记的非 `work` 域。

pub(crate) mod lock;
pub(crate) mod report;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::i18n::{tr, trf};
use crate::model::{Config, PathLayout, Scope};
use crate::resolve::validate_filename;
use crate::utils::path::{canonical, expand_home};

const LOCK_VERSION: u32 = 1;

/// 一个受保护文件的记录：普通文件只存哈希，链接文件附带目标路径与目标哈希。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum FileRecord {
    Hash(String),
    Link {
        file: String,
        target: String,
        target_hash: String,
    },
}

/// `byk.lock.json` 的结构；字段顺序即写盘顺序，`domains` 用 BTreeMap 保证稳定。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LockFile {
    pub(crate) version: u32,
    pub(crate) generated_at: i64,
    pub(crate) config: String,
    pub(crate) domains: BTreeMap<String, BTreeMap<String, FileRecord>>,
    pub(crate) total: String,
}

/// 锁文件本身不可信：缺失、读不到、原始字节哈希与 config 不一致、解析失败。
#[derive(Clone, Debug)]
pub(crate) struct LockFileFailure {
    pub(crate) path: PathBuf,
    pub(crate) reason: String,
    pub(crate) expected: Option<String>,
    pub(crate) actual: Option<String>,
}

/// 当前磁盘与锁文件记录之间的差异；名称统一写成 `<domain>: <filename>`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Diff {
    pub(crate) modified: Vec<String>,
    pub(crate) deleted: Vec<String>,
    pub(crate) added: Vec<String>,
    pub(crate) config_changed: bool,
    pub(crate) config_error: Option<String>,
    pub(crate) total_mismatch: bool,
}

/// 锁文件有效时的校验结果；`consistent` 为真才算全部通过。
pub(crate) struct Verified {
    pub(crate) lock: LockFile,
    pub(crate) lock_file_hash: String,
    pub(crate) diff: Diff,
    pub(crate) current_total: Option<String>,
    pub(crate) consistent: bool,
}

pub(crate) enum CheckResult {
    Off,
    LockFileFailed(LockFileFailure),
    Verified(Verified),
}

/// 非 `work` 的文件作用域校验结果；只比对目标文件自身（链接含目标）。
pub(crate) enum ScopeCheck {
    Allowed,
    LockFileFailed,
    /// 文件在磁盘上存在，但锁文件里没有它的记录。
    NotRecorded {
        label: String,
        path: PathBuf,
        /// 锁文件里是否登记了该域。
        domain_recorded: bool,
    },
    /// 锁文件里有记录，但磁盘上已没有这个文件。
    Missing {
        label: String,
        path: PathBuf,
    },
    Mismatch {
        label: String,
        reason: Option<String>,
    },
}

struct LoadedLock {
    lock: LockFile,
    file_hash: String,
}

struct CurrentState {
    config_hash: Result<String, String>,
    domains: BTreeMap<String, BTreeMap<String, Result<FileRecord, String>>>,
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// 生成时间展示：按电脑本地时区的 `yymmdd-hhmm`。
pub(crate) fn format_local_timestamp(seconds: i64) -> String {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .map(|time| time.format("%y%m%d-%H%M").to_string())
        .unwrap_or_else(|| tr!("unknown", "未知").to_string())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn domains_config_hash(config: &Config) -> Result<String, String> {
    let domains = config.domains_subtree()?;
    let text = serde_json::to_string(&domains).map_err(|e| {
        trf!(
            "Failed to serialize domain config: {}",
            "序列化域配置失败：{}",
            e
        )
    })?;
    Ok(sha256_hex(text.as_bytes()))
}

/// 生成一份新快照；任一候选文件/链接目标读取失败都返回错误，不产出半份数据。
pub(crate) fn snapshot_bytes(
    layout: &PathLayout,
    config: &Config,
    now: i64,
) -> Result<(LockFile, Vec<u8>), String> {
    let config_hash = domains_config_hash(config)
        .map_err(|e| trf!("Cannot hash domain config: {}", "无法计算域配置哈希：{}", e))?;
    let mut domains = BTreeMap::new();

    for domain in layout.domains().iter() {
        let mut files = BTreeMap::new();
        for (name, path) in candidate_entries(&domain.root) {
            let record = file_record(&path).map_err(|reason| {
                trf!(
                    "Cannot snapshot {}: {}",
                    "无法生成 {} 的快照：{}",
                    path.display(),
                    reason
                )
            })?;
            files.insert(name, record);
        }
        domains.insert(domain.name.clone(), files);
    }

    let mut lock = LockFile {
        version: LOCK_VERSION,
        generated_at: now,
        config: config_hash,
        domains,
        total: String::new(),
    };
    lock.total = compute_total(&lock);
    let bytes = serialize_lock(&lock)?;
    Ok((lock, bytes))
}

fn serialize_lock(lock: &LockFile) -> Result<Vec<u8>, String> {
    let mut text = serde_json::to_string_pretty(lock)
        .map_err(|e| trf!("Failed to render lock file: {}", "生成锁文件失败：{}", e))?;
    text.push('\n');
    Ok(text.into_bytes())
}

fn compute_total(lock: &LockFile) -> String {
    total_for(&lock.config, &lock.domains)
}

fn total_for(
    config_hash: &str,
    domains: &BTreeMap<String, BTreeMap<String, FileRecord>>,
) -> String {
    let mut input = Vec::new();
    field(&mut input, "config");
    field(&mut input, config_hash);

    for (domain, files) in domains {
        for (filename, record) in files {
            match record {
                FileRecord::Hash(hash) => {
                    field(&mut input, "file");
                    field(&mut input, domain);
                    field(&mut input, filename);
                    field(&mut input, hash);
                }
                FileRecord::Link {
                    file,
                    target,
                    target_hash,
                } => {
                    field(&mut input, "file");
                    field(&mut input, domain);
                    field(&mut input, filename);
                    field(&mut input, file);
                    field(&mut input, "link");
                    field(&mut input, domain);
                    field(&mut input, filename);
                    field(&mut input, target);
                    field(&mut input, target_hash);
                }
            }
        }
    }

    sha256_hex(&input)
}

fn field(input: &mut Vec<u8>, value: &str) {
    input.extend_from_slice(value.as_bytes());
    input.push(0);
}

fn candidate_entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".byk.json") else {
            continue;
        };
        if !validate_filename(stem) {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.is_file() || metadata.file_type().is_symlink() {
            candidates.push((name.to_string(), path));
        }
    }
    candidates.sort();
    candidates
}

fn file_record(path: &Path) -> Result<FileRecord, String> {
    let bytes = fs::read(path)
        .map_err(|e| trf!("cannot read {}: {}", "无法读取 {}：{}", path.display(), e))?;
    let file_hash = sha256_hex(&bytes);
    let Some(spec) = link_spec(&bytes)? else {
        return Ok(FileRecord::Hash(file_hash));
    };

    let target = resolve_link_target(&spec, path)?;
    let target_bytes = fs::read(&target).map_err(|e| {
        trf!(
            "cannot read link target {}: {}",
            "无法读取链接目标 {}：{}",
            target.display(),
            e
        )
    })?;
    Ok(FileRecord::Link {
        file: file_hash,
        target: normalized_path(&target),
        target_hash: sha256_hex(&target_bytes),
    })
}

fn link_spec(bytes: &[u8]) -> Result<Option<String>, String> {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Ok(None);
    };
    match value {
        Value::String(spec) => Ok(Some(spec)),
        Value::Array(_) => Err(tr!(
            "link file must be a JSON string, not an array",
            "链接文件必须是 JSON 字符串，而不是数组"
        )
        .to_string()),
        _ => Ok(None),
    }
}

fn resolve_link_target(spec: &str, link_path: &Path) -> Result<PathBuf, String> {
    let expanded = expand_home(spec);
    let joined = if expanded.is_relative() {
        link_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(expanded)
    } else {
        expanded
    };
    let target = canonical(&joined);

    let Some(name) = target.file_name().and_then(|name| name.to_str()) else {
        return Err(trf!(
            "link target must be a *.byk.json file: {}",
            "链接目标必须是 *.byk.json 文件：{}",
            target.display()
        ));
    };
    let Some(stem) = name.strip_suffix(".byk.json") else {
        return Err(trf!(
            "link target must be a *.byk.json file: {}",
            "链接目标必须是 *.byk.json 文件：{}",
            target.display()
        ));
    };
    if !validate_filename(stem) {
        return Err(trf!(
            "link target has an invalid file name: {}",
            "链接目标的文件名无效：{}",
            target.display()
        ));
    }
    Ok(target)
}

fn normalized_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn load_valid_lock(layout: &PathLayout) -> Result<Option<LoadedLock>, LockFileFailure> {
    let config = layout.config();
    if !config.lock_enabled() {
        return Ok(None);
    }

    let path = layout.lock_path();
    let expected = config
        .lock_value()
        .and_then(Value::as_str)
        .map(str::to_string);
    let Some(expected) = expected else {
        return Err(LockFileFailure {
            path,
            reason: tr!(
                "the `lock` value in byk.config.json is not a string",
                "byk.config.json 里的 `lock` 不是字符串"
            )
            .to_string(),
            expected: None,
            actual: None,
        });
    };

    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(LockFileFailure {
                path,
                reason: tr!("lock file is missing", "锁文件缺失").to_string(),
                expected: Some(expected),
                actual: None,
            });
        }
        Err(error) => {
            return Err(LockFileFailure {
                path,
                reason: trf!("cannot read lock file: {}", "无法读取锁文件：{}", error),
                expected: Some(expected),
                actual: None,
            });
        }
    };

    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(LockFileFailure {
            path,
            reason: tr!(
                "lock file hash does not match byk.config.json",
                "锁文件哈希与 byk.config.json 不一致"
            )
            .to_string(),
            expected: Some(expected),
            actual: Some(actual),
        });
    }

    let lock: LockFile = match serde_json::from_slice(&bytes) {
        Ok(lock) => lock,
        Err(error) => {
            return Err(LockFileFailure {
                path,
                reason: trf!("invalid lock file JSON: {}", "锁文件 JSON 无效：{}", error),
                expected: Some(expected),
                actual: Some(actual),
            });
        }
    };
    if lock.version != LOCK_VERSION {
        return Err(LockFileFailure {
            path,
            reason: trf!(
                "unsupported lock version: {}",
                "不支持的锁版本：{}",
                lock.version
            ),
            expected: Some(expected),
            actual: Some(actual),
        });
    }

    Ok(Some(LoadedLock {
        lock,
        file_hash: actual,
    }))
}

fn collect_current(layout: &PathLayout) -> CurrentState {
    let config_hash = domains_config_hash(layout.config());
    let mut domains = BTreeMap::new();
    for domain in layout.domains().iter() {
        let mut files = BTreeMap::new();
        for (name, path) in candidate_entries(&domain.root) {
            files.insert(name, file_record(&path));
        }
        domains.insert(domain.name.clone(), files);
    }
    CurrentState {
        config_hash,
        domains,
    }
}

/// 完整校验：锁文件防篡改 → 解析 → 配置/文件/链接目标/total 比对。
pub(crate) fn check_full(layout: &PathLayout) -> CheckResult {
    let loaded = match load_valid_lock(layout) {
        Ok(Some(loaded)) => loaded,
        Ok(None) => return CheckResult::Off,
        Err(failure) => return CheckResult::LockFileFailed(failure),
    };
    CheckResult::Verified(verified_against(loaded.lock, loaded.file_hash, layout))
}

/// 只校验锁文件本身，不看 config 是否启用：`hash lock` 采用旧基线前用它判断合法性与冲突。
pub(crate) fn inspect_lock_file(layout: &PathLayout) -> Result<Option<Verified>, String> {
    let path = layout.lock_path();
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(trf!(
                "cannot read lock file: {}",
                "无法读取锁文件：{}",
                error
            ));
        }
    };
    let lock: LockFile = serde_json::from_slice(&bytes)
        .map_err(|error| trf!("invalid lock file JSON: {}", "锁文件 JSON 无效：{}", error))?;
    if lock.version != LOCK_VERSION {
        return Err(trf!(
            "unsupported lock version: {}",
            "不支持的锁版本：{}",
            lock.version
        ));
    }
    Ok(Some(verified_against(lock, sha256_hex(&bytes), layout)))
}

fn verified_against(lock: LockFile, lock_file_hash: String, layout: &PathLayout) -> Verified {
    let current = collect_current(layout);
    let mut diff = Diff::default();

    match &current.config_hash {
        Ok(hash) if hash == &lock.config => {}
        Ok(_) => diff.config_changed = true,
        Err(error) => {
            diff.config_changed = true;
            diff.config_error = Some(error.clone());
        }
    }

    let mut all_records_ok = true;
    let mut current_records: BTreeMap<String, BTreeMap<String, FileRecord>> = BTreeMap::new();
    for (domain, files) in &current.domains {
        let mut records = BTreeMap::new();
        for (filename, result) in files {
            match result {
                Ok(record) => {
                    records.insert(filename.clone(), record.clone());
                }
                Err(_) => all_records_ok = false,
            }
        }
        current_records.insert(domain.clone(), records);
    }

    let domain_names: BTreeSet<&String> =
        lock.domains.keys().chain(current.domains.keys()).collect();
    for domain in domain_names {
        let locked = lock.domains.get(domain);
        let current_files = current.domains.get(domain);

        if let Some(locked_files) = locked {
            for (filename, locked_record) in locked_files {
                let label = format!("{domain}: {filename}");
                match current_files.and_then(|files| files.get(filename)) {
                    None => diff.deleted.push(label),
                    Some(Ok(current_record)) if current_record == locked_record => {}
                    Some(Ok(_)) | Some(Err(_)) => diff.modified.push(label),
                }
            }
        }

        if let Some(files) = current_files {
            for filename in files.keys() {
                if locked
                    .and_then(|locked_files| locked_files.get(filename))
                    .is_none()
                {
                    diff.added.push(format!("{domain}: {filename}"));
                }
            }
        }
    }

    let current_total = match (&current.config_hash, all_records_ok) {
        (Ok(config_hash), true) => Some(total_for(config_hash, &current_records)),
        _ => None,
    };
    let total_mismatch = current_total
        .as_ref()
        .is_none_or(|total| total != &lock.total);
    diff.total_mismatch = total_mismatch;

    let consistent = diff.modified.is_empty()
        && diff.deleted.is_empty()
        && diff.added.is_empty()
        && !diff.config_changed
        && diff.config_error.is_none()
        && !total_mismatch;

    Verified {
        lock,
        lock_file_hash,
        diff,
        current_total,
        consistent,
    }
}

/// 路由层文件作用域校验：只验锁文件防篡改与目标文件自身哈希，不扫其他文件。
///
/// `work@` 完全不进入校验；`alias.run` 在加载/解析目标别名文件之前调用这里。
pub(crate) fn check_scope(layout: &PathLayout, scope: &Scope, stem: &str) -> ScopeCheck {
    if matches!(scope, Scope::Work) || !layout.config().lock_enabled() {
        return ScopeCheck::Allowed;
    }
    let loaded = match load_valid_lock(layout) {
        Ok(Some(loaded)) => loaded,
        Ok(None) => return ScopeCheck::Allowed,
        Err(_) => return ScopeCheck::LockFileFailed,
    };

    let filename = if stem.is_empty() {
        ".byk.json".to_string()
    } else {
        format!("{stem}.byk.json")
    };
    let label = format!("{}: {filename}", scope.name());
    let Some(root) = layout.root_of(scope) else {
        return ScopeCheck::Allowed;
    };
    let path = root.join(&filename);

    let domain = loaded.lock.domains.get(scope.name());
    let record = domain.and_then(|files| files.get(&filename));
    match fs::symlink_metadata(&path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return match record {
                Some(_) => ScopeCheck::Missing { label, path },
                // 磁盘与锁文件都没有它：不是完整性冲突，让普通查找报文件不存在。
                None => ScopeCheck::Allowed,
            };
        }
        Err(error) => {
            return ScopeCheck::Mismatch {
                label,
                reason: Some(trf!("cannot inspect file: {}", "无法检查文件：{}", error)),
            };
        }
    }
    let Some(record) = record else {
        return ScopeCheck::NotRecorded {
            label,
            path,
            domain_recorded: domain.is_some(),
        };
    };
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return ScopeCheck::Mismatch {
                label,
                reason: Some(trf!("cannot read file: {}", "无法读取文件：{}", error)),
            };
        }
    };

    match record {
        FileRecord::Hash(expected) => {
            if sha256_hex(&bytes) == *expected {
                ScopeCheck::Allowed
            } else {
                ScopeCheck::Mismatch {
                    label,
                    reason: None,
                }
            }
        }
        FileRecord::Link {
            file,
            target,
            target_hash,
        } => {
            if sha256_hex(&bytes) != *file {
                return ScopeCheck::Mismatch {
                    label,
                    reason: None,
                };
            }
            let target_path = PathBuf::from(target);
            let target_bytes = match fs::read(&target_path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    return ScopeCheck::Mismatch {
                        label,
                        reason: Some(trf!(
                            "cannot read link target: {}",
                            "无法读取链接目标：{}",
                            error
                        )),
                    };
                }
            };
            if sha256_hex(&target_bytes) == *target_hash {
                ScopeCheck::Allowed
            } else {
                ScopeCheck::Mismatch {
                    label,
                    reason: Some(
                        tr!("link target hash mismatch", "链接目标哈希不匹配").to_string(),
                    ),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::path::Path;

    fn layout_at(root: &Path) -> PathLayout {
        PathLayout::from_dirs(root.to_path_buf(), root.join("alias"))
    }

    fn write_config(root: &Path, value: &Value) {
        fs::create_dir_all(root.join("cli")).unwrap();
        fs::write(
            root.join("cli").join("byk.config.json"),
            serde_json::to_string_pretty(value).unwrap() + "\n",
        )
        .unwrap();
    }

    fn layout_with_alias(root: &Path, content: &str) -> (PathLayout, PathBuf) {
        let alias = root.join("alias");
        fs::create_dir_all(&alias).unwrap();
        let file = alias.join("ops.byk.json");
        fs::write(&file, content).unwrap();
        (layout_at(root), file)
    }

    fn write_lock(layout: &PathLayout, config: &Config, now: i64) -> LockFile {
        let (lock, bytes) = snapshot_bytes(layout, config, now).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let path = layout.lock_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        lock
    }

    fn enable(root: &Path) -> PathLayout {
        let layout = layout_at(root);
        let bytes = fs::read(layout.lock_path()).unwrap();
        let mut config_value: Value = fs::read_to_string(layout.config_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| json!({}));
        config_value
            .as_object_mut()
            .unwrap()
            .insert("lock".into(), Value::String(sha256_hex(&bytes)));
        write_config(root, &config_value);
        layout_at(root)
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn domain_config_hash_ignores_lock_net_and_whitespace() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write_config(
            root,
            &json!({
                "net": {"github": "direct"},
                "domains": {"alias": {"path": "/x", "merge": true}}
            }),
        );
        let first = domains_config_hash(layout_at(root).config()).unwrap();

        fs::write(
            root.join("cli").join("byk.config.json"),
            "{\n \"lock\":\"whatever\", \"domains\": {\"alias\": {\"merge\": true, \"path\": \"/x\"}}, \"net\": {\"github\": \"ghproxy\"}\n}\n",
        )
        .unwrap();
        let second = domains_config_hash(layout_at(root).config()).unwrap();
        assert_eq!(first, second);

        fs::write(
            root.join("cli").join("byk.config.json"),
            json!({"domains": {}}).to_string(),
        )
        .unwrap();
        let empty = domains_config_hash(layout_at(root).config()).unwrap();
        fs::write(root.join("cli").join("byk.config.json"), "{}").unwrap();
        assert_eq!(
            empty,
            domains_config_hash(layout_at(root).config()).unwrap()
        );
    }

    #[test]
    fn snapshot_records_files_links_and_total() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, ops) = layout_with_alias(root, r#"{"build":"echo hi"}"#);
        let shared = root.join("shared.byk.json");
        fs::write(&shared, r#"{"deploy":"echo deploy"}"#).unwrap();
        fs::create_dir_all(root.join("alias")).unwrap();
        let linked = root.join("alias").join("linked.byk.json");
        fs::write(
            &linked,
            serde_json::to_string(shared.to_str().unwrap()).unwrap(),
        )
        .unwrap();
        fs::write(root.join("alias").join(".byk.json"), "{}").unwrap();
        fs::write(root.join("alias").join("bad.byk.json"), "{not json").unwrap();

        let config = layout.config();
        let (lock, bytes) = snapshot_bytes(&layout, config, 1_800_000_000).unwrap();

        assert_eq!(lock.version, 1);
        assert_eq!(lock.generated_at, 1_800_000_000);
        assert_eq!(lock.total.len(), 64);
        assert!(!lock.domains.contains_key("work"));

        let files = &lock.domains["alias"];
        assert_eq!(
            files["ops.byk.json"],
            FileRecord::Hash(sha256_hex(fs::read(&ops).unwrap().as_slice()))
        );
        assert_eq!(
            files["bad.byk.json"],
            FileRecord::Hash(sha256_hex(b"{not json"))
        );
        assert!(files.contains_key(".byk.json"));

        let FileRecord::Link {
            file,
            target,
            target_hash,
        } = &files["linked.byk.json"]
        else {
            panic!("expected a link record");
        };
        assert_eq!(file, &sha256_hex(fs::read(&linked).unwrap().as_slice()));
        assert_eq!(target, &normalized_path(&canonical(&shared)));
        assert_eq!(
            target_hash,
            &sha256_hex(fs::read(&shared).unwrap().as_slice())
        );

        let rendered: LockFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(rendered, lock);
        let mut changed = lock.clone();
        changed
            .domains
            .get_mut("alias")
            .unwrap()
            .insert("ops.byk.json".into(), FileRecord::Hash("0".repeat(64)));
        assert_ne!(compute_total(&changed), lock.total);
    }

    #[test]
    fn check_full_detects_modified_added_deleted_and_config_changes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, ops) = layout_with_alias(root, r#"{"build":"echo hi"}"#);
        write_lock(&layout, layout.config(), 1_800_000_000);
        let layout = enable(root);

        let CheckResult::Verified(verified) = check_full(&layout) else {
            panic!("expected valid lock file");
        };
        assert!(verified.consistent);
        assert_eq!(verified.diff, Diff::default());

        fs::write(&ops, r#"{"build":"echo changed"}"#).unwrap();
        fs::write(root.join("alias").join("new.byk.json"), "{}").unwrap();
        fs::remove_file(root.join("alias").join("old.byk.json")).ok();

        let CheckResult::Verified(modified) = check_full(&layout) else {
            panic!("expected valid lock file");
        };
        assert!(!modified.consistent);
        assert_eq!(modified.diff.modified, vec!["alias: ops.byk.json"]);
        assert_eq!(modified.diff.added, vec!["alias: new.byk.json"]);
        assert!(!modified.diff.config_changed);
        assert!(modified.current_total.is_some());

        write_config(
            root,
            &json!({"lock": modified.lock_file_hash, "domains": {"alias": {"path": root.join("alias")}}}),
        );
        let layout = layout_at(root);
        let CheckResult::Verified(config_changed) = check_full(&layout) else {
            panic!("expected valid lock file");
        };
        assert!(config_changed.diff.config_changed);
    }

    #[test]
    fn check_full_reports_missing_and_deleted_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, ops) = layout_with_alias(root, r#"{"build":"echo hi"}"#);
        write_lock(&layout, layout.config(), 1_800_000_000);
        let layout = enable(root);

        fs::remove_file(&ops).unwrap();
        let CheckResult::Verified(verified) = check_full(&layout) else {
            panic!("expected valid lock file");
        };
        assert_eq!(verified.diff.deleted, vec!["alias: ops.byk.json"]);
    }

    #[test]
    fn lock_file_tamper_and_invalid_json_are_lock_failures() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, _ops) = layout_with_alias(root, r#"{"build":"echo hi"}"#);
        write_lock(&layout, layout.config(), 1_800_000_000);
        let layout = enable(root);

        fs::write(layout.lock_path(), "{not json").unwrap();
        let CheckResult::LockFileFailed(failure) = check_full(&layout) else {
            panic!("expected lock failure");
        };
        assert!(
            failure.reason.contains("does not match"),
            "{}",
            failure.reason
        );

        let bad = b"{not json".to_vec();
        write_config(root, &json!({"lock": sha256_hex(&bad), "domains": {}}));
        fs::write(layout.lock_path(), &bad).unwrap();
        let layout = layout_at(root);
        let CheckResult::LockFileFailed(failure) = check_full(&layout) else {
            panic!("expected lock failure");
        };
        assert!(
            failure.reason.contains("invalid lock file JSON"),
            "{}",
            failure.reason
        );
    }

    #[test]
    fn lock_failure_for_missing_file_or_missing_lock_field() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, _ops) = layout_with_alias(root, "{}");
        let _lock = write_lock(&layout, layout.config(), 1_800_000_000);
        write_config(root, &json!({"lock": "0".repeat(64)}));
        fs::remove_file(layout.lock_path()).unwrap();
        let layout = layout_at(root);

        let CheckResult::LockFileFailed(failure) = check_full(&layout) else {
            panic!("expected lock failure");
        };
        assert_eq!(failure.actual, None);
        assert!(failure.reason.contains("missing"), "{}", failure.reason);
    }

    fn check_scope_at(layout: &PathLayout, domain: &str, stem: &str) -> ScopeCheck {
        check_scope(layout, &Scope::Named(domain.to_string()), stem)
    }

    #[test]
    fn scope_check_only_validates_target_file_and_link_target() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, ops) = layout_with_alias(root, r#"{"build":"echo hi"}"#);
        let other = root.join("alias").join("other.byk.json");
        fs::write(&other, r#"{"x":"echo x"}"#).unwrap();
        let shared = root.join("shared.byk.json");
        fs::write(&shared, r#"{"deploy":"echo deploy"}"#).unwrap();
        let linked = root.join("alias").join("linked.byk.json");
        fs::write(
            &linked,
            serde_json::to_string(shared.to_str().unwrap()).unwrap(),
        )
        .unwrap();

        let lock = write_lock(&layout, layout.config(), 1_800_000_000);
        let layout = enable(root);
        assert!(matches!(
            check_scope_at(&layout, "alias", "ops"),
            ScopeCheck::Allowed
        ));
        assert!(matches!(
            check_scope_at(&layout, "alias", "linked"),
            ScopeCheck::Allowed
        ));

        fs::write(&ops, r#"{"build":"echo changed"}"#).unwrap();
        assert!(matches!(
            check_scope_at(&layout, "alias", "ops"),
            ScopeCheck::Mismatch { .. }
        ));
        // 其他文件变了不影响这个文件。
        assert!(matches!(
            check_scope_at(&layout, "alias", "other"),
            ScopeCheck::Allowed
        ));

        fs::write(&shared, r#"{"deploy":"echo other"}"#).unwrap();
        assert!(matches!(
            check_scope_at(&layout, "alias", "linked"),
            ScopeCheck::Mismatch { ref reason, .. } if reason.as_deref() == Some("link target hash mismatch")
        ));

        fs::write(root.join("alias").join("new.byk.json"), "{}").unwrap();
        assert!(matches!(
            check_scope_at(&layout, "alias", "new"),
            ScopeCheck::NotRecorded { .. }
        ));

        // work@ 永远跳过，包括锁文件已损坏。
        fs::write(layout.lock_path(), "{bad").unwrap();
        assert!(matches!(
            check_scope(&layout, &Scope::Work, "ops"),
            ScopeCheck::Allowed
        ));
        assert!(matches!(
            check_scope_at(&layout, "alias", "other"),
            ScopeCheck::LockFileFailed
        ));
        let _ = lock;
    }

    #[test]
    fn scope_check_distinguishes_absent_unrecorded_and_deleted_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, ops) = layout_with_alias(root, r#"{"build":"echo hi"}"#);
        let _lock = write_lock(&layout, layout.config(), 1_800_000_000);
        let layout = enable(root);

        // 磁盘与锁文件都没有：不拦截，交给普通查找报文件不存在。
        assert!(matches!(
            check_scope_at(&layout, "alias", "ghost"),
            ScopeCheck::Allowed
        ));

        // 磁盘存在、锁里没有：未登记，且所属域已登记。
        fs::write(root.join("alias").join("added.byk.json"), "{}").unwrap();
        assert!(matches!(
            check_scope_at(&layout, "alias", "added"),
            ScopeCheck::NotRecorded {
                domain_recorded: true,
                ..
            }
        ));

        // 锁里有记录、磁盘缺失：单独区分，不再归入 Mismatch。
        fs::remove_file(&ops).unwrap();
        assert!(matches!(
            check_scope_at(&layout, "alias", "ops"),
            ScopeCheck::Missing { .. }
        ));

        // 锁开启后新登记的域：域和文件都不在锁里。
        let extra = root.join("extra");
        fs::create_dir_all(&extra).unwrap();
        fs::write(extra.join("x.byk.json"), "{}").unwrap();
        let mut config_value: Value =
            serde_json::from_str(&fs::read_to_string(layout.config_path()).unwrap()).unwrap();
        config_value
            .as_object_mut()
            .unwrap()
            .insert("domains".into(), json!({"extra": {"path": extra}}));
        write_config(root, &config_value);
        let layout = layout_at(root);
        assert!(matches!(
            check_scope_at(&layout, "extra", "x"),
            ScopeCheck::NotRecorded {
                domain_recorded: false,
                ..
            }
        ));
    }

    #[test]
    fn scope_check_does_not_parse_alias_json() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let (layout, ops) = layout_with_alias(root, "{not json");
        let lock = write_lock(&layout, layout.config(), 1_800_000_000);
        let layout = enable(root);
        assert!(matches!(
            check_scope_at(&layout, "alias", "ops"),
            ScopeCheck::Allowed
        ));
        // 改动后才被哈希拦截，而不是解析报错。
        fs::write(&ops, "{other").unwrap();
        assert!(matches!(
            check_scope_at(&layout, "alias", "ops"),
            ScopeCheck::Mismatch { .. }
        ));
        let _ = lock;
    }

    #[test]
    fn timestamp_has_local_format() {
        let formatted = format_local_timestamp(0);
        let bytes = formatted.as_bytes();
        assert_eq!(bytes.len(), 11, "{formatted}");
        assert_eq!(bytes[6], b'-');
        assert!(bytes[..6].iter().all(u8::is_ascii_digit));
        assert!(bytes[7..].iter().all(u8::is_ascii_digit));
        assert_eq!(format_local_timestamp(i64::MIN), "unknown");
    }
}
