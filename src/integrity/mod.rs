//! 目录级别名文件完整性锁：快照、锁文件校验与差异比较。
//!
//! 锁文件固定为目录下的 `.byk-lock`，存在即锁、不存在即未锁；内容完全自包含，
//! 不依赖任何外部状态，非法 JSON 或结构不符一律视为校验失败。当前 CLI 只对
//! 全局别名目录启用，但这里的接口只认目录路径。

pub(crate) mod lock;
pub(crate) mod report;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::i18n::{tr, trf};
use crate::resolve::validate_filename;
use crate::utils::path::{canonical, display_path, expand_home};

const LOCK_VERSION: u32 = 3;

/// 锁文件名：不带后缀，格式由内部读写函数决定，将来换格式不改名。
pub(crate) const LOCK_FILE_NAME: &str = ".byk-lock";

/// 锁文件路径：`<目录>/.byk-lock`。
pub(crate) fn lock_path(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE_NAME)
}

/// 一个受保护文件的记录：普通文件只存哈希，链接文件附带目标路径与目标哈希。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum FileRecord {
    Hash(String),
    Link(LinkRecord),
}

/// 链接文件记录；结构严格，多出字段按锁文件非法处理。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkRecord {
    pub(crate) file: String,
    pub(crate) target: String,
    pub(crate) target_hash: String,
}

/// `.byk-lock` 的结构；字段顺序即写盘顺序，`files` 用 BTreeMap 保证稳定。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LockFile {
    pub(crate) version: u32,
    pub(crate) generated_at: i64,
    pub(crate) files: BTreeMap<String, FileRecord>,
    pub(crate) total: String,
}

/// 锁文件本身不可信：读不到、非法 JSON、结构不符或内部不一致。
#[derive(Clone, Debug)]
pub(crate) struct LockFileFailure {
    pub(crate) path: PathBuf,
    pub(crate) reason: String,
}

/// 当前磁盘与锁文件记录之间的差异；名称是别名文件名。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Diff {
    pub(crate) modified: Vec<String>,
    pub(crate) deleted: Vec<String>,
    pub(crate) added: Vec<String>,
    pub(crate) total_mismatch: bool,
}

/// 锁文件有效时的校验结果；`consistent` 为真才算全部通过。
pub(crate) struct Verified {
    pub(crate) lock: LockFile,
    pub(crate) diff: Diff,
    pub(crate) current_total: Option<String>,
    pub(crate) consistent: bool,
}

pub(crate) enum CheckResult {
    Off,
    LockFileFailed(LockFileFailure),
    Verified(Verified),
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

/// 目录里是否存在可锁定的别名文件（只看 `*.byk.json`，`.byk-lock` 不算）。
pub(crate) fn has_alias_files(dir: &Path) -> bool {
    !candidate_entries(dir).is_empty()
}

/// 生成一份新快照；目录里没有别名文件或任一文件/链接目标读取失败都返回错误。
pub(crate) fn snapshot_bytes(dir: &Path, now: i64) -> Result<(LockFile, Vec<u8>), String> {
    let entries = candidate_entries(dir);
    if entries.is_empty() {
        return Err(trf!(
            "No alias files to lock in {}",
            "目录中没有可锁定的别名文件：{}",
            display_path(dir)
        ));
    }

    let mut files = BTreeMap::new();
    for (name, path) in entries {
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

    let mut lock = LockFile {
        version: LOCK_VERSION,
        generated_at: now,
        files,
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
    total_for(&lock.files)
}

fn total_for(files: &BTreeMap<String, FileRecord>) -> String {
    let mut input = Vec::new();
    for (filename, record) in files {
        field(&mut input, "file");
        field(&mut input, filename);
        match record {
            FileRecord::Hash(hash) => {
                field(&mut input, hash);
            }
            FileRecord::Link(link) => {
                field(&mut input, &link.file);
                field(&mut input, "link");
                field(&mut input, &link.target);
                field(&mut input, &link.target_hash);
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
    Ok(FileRecord::Link(LinkRecord {
        file: file_hash,
        target: normalized_path(&target),
        target_hash: sha256_hex(&target_bytes),
    }))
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

fn load_lock(dir: &Path) -> Result<Option<LockFile>, LockFileFailure> {
    let path = lock_path(dir);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(LockFileFailure {
                path,
                reason: trf!("cannot read lock file: {}", "无法读取锁文件：{}", error),
            });
        }
    };

    let lock: LockFile = serde_json::from_slice(&bytes).map_err(|error| LockFileFailure {
        path: path.clone(),
        reason: trf!("invalid lock file JSON: {}", "锁文件 JSON 无效：{}", error),
    })?;
    validate_lock(&lock).map_err(|reason| LockFileFailure {
        path: path.clone(),
        reason,
    })?;
    Ok(Some(lock))
}

/// 锁文件结构校验：版本、非空、文件名、哈希格式与总哈希重算都必须一致。
fn validate_lock(lock: &LockFile) -> Result<(), String> {
    if lock.version != LOCK_VERSION {
        return Err(trf!(
            "unsupported lock version: {}",
            "不支持的锁版本：{}",
            lock.version
        ));
    }
    if lock.files.is_empty() {
        return Err(tr!(
            "lock file records no alias files",
            "锁文件没有任何别名文件记录"
        )
        .to_string());
    }
    for (filename, record) in &lock.files {
        if !is_alias_filename(filename) {
            return Err(trf!(
                "invalid alias file name in lock file: {}",
                "锁文件里的别名文件名无效：{}",
                filename
            ));
        }
        match record {
            FileRecord::Hash(hash) => validate_hash(hash)?,
            FileRecord::Link(link) => {
                validate_hash(&link.file)?;
                if link.target.is_empty() {
                    return Err(tr!(
                        "link target path is empty in lock file",
                        "锁文件里的链接目标路径为空"
                    )
                    .to_string());
                }
                validate_hash(&link.target_hash)?;
            }
        }
    }
    if lock.total != total_for(&lock.files) {
        return Err(tr!(
            "lock file total hash does not match its file records",
            "锁文件的总哈希与文件记录不一致"
        )
        .to_string());
    }
    Ok(())
}

fn validate_hash(hash: &str) -> Result<(), String> {
    if is_sha256_hex(hash) {
        Ok(())
    } else {
        Err(trf!(
            "invalid hash in lock file: {}",
            "锁文件里的哈希无效：{}",
            hash
        ))
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_alias_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".byk.json") else {
        return false;
    };
    validate_filename(stem)
}

fn collect_current(dir: &Path) -> BTreeMap<String, Result<FileRecord, String>> {
    let mut files = BTreeMap::new();
    for (name, path) in candidate_entries(dir) {
        files.insert(name, file_record(&path));
    }
    files
}

/// 完整校验：读锁文件并严格校验结构 → 文件/链接目标/total 比对。
pub(crate) fn check_dir(dir: &Path) -> CheckResult {
    match load_lock(dir) {
        Ok(Some(lock)) => CheckResult::Verified(verified_against(lock, dir)),
        Ok(None) => CheckResult::Off,
        Err(failure) => CheckResult::LockFileFailed(failure),
    }
}

fn verified_against(lock: LockFile, dir: &Path) -> Verified {
    let current = collect_current(dir);
    let mut diff = Diff::default();

    let mut all_records_ok = true;
    let mut current_records = BTreeMap::new();
    for (filename, result) in &current {
        match result {
            Ok(record) => {
                current_records.insert(filename.clone(), record.clone());
            }
            Err(_) => all_records_ok = false,
        }
    }

    for (filename, locked_record) in &lock.files {
        match current.get(filename) {
            None => diff.deleted.push(filename.clone()),
            Some(Ok(current_record)) if current_record == locked_record => {}
            Some(Ok(_)) | Some(Err(_)) => diff.modified.push(filename.clone()),
        }
    }
    for filename in current.keys() {
        if !lock.files.contains_key(filename) {
            diff.added.push(filename.clone());
        }
    }

    let current_total = all_records_ok.then(|| total_for(&current_records));
    let total_mismatch = current_total
        .as_ref()
        .is_none_or(|total| total != &lock.total);
    diff.total_mismatch = total_mismatch;

    let consistent = diff.modified.is_empty()
        && diff.deleted.is_empty()
        && diff.added.is_empty()
        && !total_mismatch;

    Verified {
        lock,
        diff,
        current_total,
        consistent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::path::Path;

    fn write_alias(dir: &Path, stem: &str, content: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("{stem}.byk.json"));
        fs::write(&path, content).unwrap();
        path
    }

    fn write_lock(dir: &Path, now: i64) -> LockFile {
        let (lock, bytes) = snapshot_bytes(dir, now).unwrap();
        fs::write(lock_path(dir), bytes).unwrap();
        lock
    }

    fn failure_reason(dir: &Path) -> String {
        let CheckResult::LockFileFailed(failure) = check_dir(dir) else {
            panic!("expected lock failure");
        };
        failure.reason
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
    fn lock_file_lives_in_the_directory() {
        assert_eq!(
            lock_path(Path::new("/tmp/alias")),
            PathBuf::from("/tmp/alias/.byk-lock")
        );
    }

    #[test]
    fn snapshot_records_files_links_and_total() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("alias");
        let ops = write_alias(&dir, "ops", r#"{"build":"echo hi"}"#);
        let shared = root.join("shared.byk.json");
        fs::write(&shared, r#"{"deploy":"echo deploy"}"#).unwrap();
        let linked = dir.join("linked.byk.json");
        fs::write(
            &linked,
            serde_json::to_string(shared.to_str().unwrap()).unwrap(),
        )
        .unwrap();
        fs::write(dir.join(".byk.json"), "{}").unwrap();
        fs::write(dir.join("bad.byk.json"), "{not json").unwrap();
        fs::write(dir.join(".byk-lock"), "ignored").unwrap();

        let (lock, bytes) = snapshot_bytes(&dir, 1_800_000_000).unwrap();

        assert_eq!(lock.version, LOCK_VERSION);
        assert_eq!(lock.generated_at, 1_800_000_000);
        assert_eq!(lock.total.len(), 64);

        let files = &lock.files;
        assert!(!files.contains_key(".byk-lock"));
        assert_eq!(
            files["ops.byk.json"],
            FileRecord::Hash(sha256_hex(fs::read(&ops).unwrap().as_slice()))
        );
        assert_eq!(
            files["bad.byk.json"],
            FileRecord::Hash(sha256_hex(b"{not json"))
        );
        assert!(files.contains_key(".byk.json"));

        let FileRecord::Link(link) = &files["linked.byk.json"] else {
            panic!("expected a link record");
        };
        assert_eq!(link.file, sha256_hex(fs::read(&linked).unwrap().as_slice()));
        assert_eq!(link.target, normalized_path(&canonical(&shared)));
        assert_eq!(
            link.target_hash,
            sha256_hex(fs::read(&shared).unwrap().as_slice())
        );

        let rendered: LockFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(rendered, lock);
        let mut changed = lock.clone();
        changed
            .files
            .insert("ops.byk.json".into(), FileRecord::Hash("0".repeat(64)));
        assert_ne!(compute_total(&changed), lock.total);
    }

    #[test]
    fn snapshot_rejects_directory_without_alias_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join("other.txt"), "hi").unwrap();
        fs::write(dir.join(".byk-lock"), "ignored").unwrap();
        assert!(!has_alias_files(dir));
        let error = snapshot_bytes(dir, 1).unwrap_err();
        assert!(error.contains("No alias files to lock"), "{error}");

        write_alias(dir, "", "{}");
        assert!(has_alias_files(dir));
        assert!(snapshot_bytes(dir, 1).is_ok());
    }

    #[test]
    fn check_dir_is_off_without_lock_file() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        write_alias(dir, "ops", "{}");
        assert!(matches!(check_dir(dir), CheckResult::Off));
    }

    #[test]
    fn check_dir_detects_modified_added_and_deleted_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let ops = write_alias(dir, "ops", r#"{"build":"echo hi"}"#);
        let old = write_alias(dir, "old", r#"{"old":"echo old"}"#);
        write_lock(dir, 1_800_000_000);

        let CheckResult::Verified(verified) = check_dir(dir) else {
            panic!("expected valid lock file");
        };
        assert!(verified.consistent);
        assert_eq!(verified.diff, Diff::default());

        fs::write(&ops, r#"{"build":"echo changed"}"#).unwrap();
        fs::write(dir.join("new.byk.json"), "{}").unwrap();
        fs::remove_file(&old).unwrap();

        let CheckResult::Verified(modified) = check_dir(dir) else {
            panic!("expected valid lock file");
        };
        assert!(!modified.consistent);
        assert_eq!(modified.diff.modified, vec!["ops.byk.json"]);
        assert_eq!(modified.diff.added, vec!["new.byk.json"]);
        assert_eq!(modified.diff.deleted, vec!["old.byk.json"]);
        assert!(modified.current_total.is_some());
    }

    #[test]
    fn check_dir_reports_deleted_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let ops = write_alias(dir, "ops", r#"{"build":"echo hi"}"#);
        write_lock(dir, 1_800_000_000);

        fs::remove_file(&ops).unwrap();
        let CheckResult::Verified(verified) = check_dir(dir) else {
            panic!("expected valid lock file");
        };
        assert_eq!(verified.diff.deleted, vec!["ops.byk.json"]);
    }

    #[test]
    fn strict_lock_validation_rejects_bad_structure() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let ops = write_alias(dir, "ops", r#"{"build":"echo hi"}"#);
        let lock = write_lock(dir, 1_800_000_000);
        let valid_hash = sha256_hex(fs::read(&ops).unwrap().as_slice());

        fs::write(lock_path(dir), "{not json").unwrap();
        assert!(failure_reason(dir).contains("invalid lock file JSON"));

        let cases = [
            (
                json!({"version": 2, "generated_at": 0, "files": lock.files, "total": lock.total}),
                "unsupported lock version",
            ),
            (
                json!({"version": 3, "generated_at": 0, "files": {}, "total": sha256_hex(b"")}),
                "records no alias files",
            ),
            (
                json!({"version": 3, "generated_at": 0, "files": {"ops.byk.json": valid_hash}, "total": lock.total, "extra": true}),
                "invalid lock file JSON",
            ),
            (
                json!({"version": 3, "generated_at": 0, "files": {"bad.txt": valid_hash}, "total": "0".repeat(64)}),
                "invalid alias file name",
            ),
            (
                json!({"version": 3, "generated_at": 0, "files": {"ops.byk.json": "zzz"}, "total": "0".repeat(64)}),
                "invalid hash",
            ),
            (
                json!({"version": 3, "generated_at": 0, "files": {"ops.byk.json": valid_hash}, "total": "0".repeat(64)}),
                "total hash does not match",
            ),
            (
                json!({"version": 3, "generated_at": 0, "files": {"ops.byk.json": {"file": valid_hash, "target": "/x", "target_hash": valid_hash, "extra": 1}}, "total": "0".repeat(64)}),
                "invalid lock file JSON",
            ),
        ];
        for (value, expected) in cases {
            fs::write(lock_path(dir), serde_json::to_vec(&value).unwrap()).unwrap();
            let reason = failure_reason(dir);
            assert!(reason.contains(expected), "{expected}: {reason}");
        }
    }

    #[test]
    fn check_dir_does_not_parse_alias_json() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let ops = write_alias(dir, "ops", "{not json");
        write_lock(dir, 1_800_000_000);
        assert!(matches!(check_dir(dir), CheckResult::Verified(v) if v.consistent));
        fs::write(&ops, "{other").unwrap();
        assert!(matches!(check_dir(dir), CheckResult::Verified(v) if !v.consistent));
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
