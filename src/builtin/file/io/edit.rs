//! 同一个别名文件的读写流程：存在性、symlink/目录保护、JSON 校验与落盘。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::builtin::file::io::path::resolve_target;
use crate::i18n::trf;
use crate::model::{PathLayout, Scope};
use crate::utils::json;

/// 读取对象根文件并做全部前置检查，交给调用方决定怎么改、要不要写回。
///
/// `action` 用于链接文件报错（`set` / `remove` / `merge`）；`missing_hint` 追加到
/// “File not found” 之后。
pub(crate) fn load_object(
    scope: &Scope,
    stem: &str,
    layout: &PathLayout,
    missing_hint: Option<String>,
    action: &str,
) -> Result<(PathBuf, Value), String> {
    let path = resolve_target(scope, stem, layout)?;

    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let mut message = trf!("File not found: {}", "文件不存在：{}", path.display());
            if let Some(hint) = missing_hint {
                message.push('\n');
                message.push_str(&hint);
            }
            return Err(message);
        }
        Err(e) => {
            return Err(trf!(
                "Failed to inspect {}: {}",
                "检查 {} 失败：{}",
                path.display(),
                e
            ));
        }
    };

    if metadata.file_type().is_symlink() {
        return Err(trf!(
            "Refusing to rewrite symlink: {}",
            "拒绝重写符号链接：{}",
            path.display()
        ));
    }
    if metadata.file_type().is_dir() {
        return Err(trf!(
            "Refusing to edit directory: {}",
            "拒绝编辑目录：{}",
            path.display()
        ));
    }

    let root = json::read_value(&path)?;
    match &root {
        Value::Object(_) => Ok((path, root)),
        Value::String(_) => Err(trf!(
            "Cannot {} aliases in a link file: {}\nHint: edit the link target directly",
            "无法在链接文件里 {} 别名：{}\n提示：请直接编辑链接目标",
            action,
            path.display()
        )),
        _ => Err(trf!(
            "Not an alias file: {}",
            "不是别名文件：{}",
            path.display()
        )),
    }
}

/// 落盘一个已经改好的根值。
pub(crate) fn store_object(path: &Path, root: &Value) -> Result<(), String> {
    json::write_value(path, root)
}

/// 读取对象根文件，交给 `edit` 修改后统一写回。
///
/// `action` 用于链接文件报错（`set` / `remove`）；`missing_hint` 追加到
/// “File not found” 之后。
pub(crate) fn object<T>(
    scope: &Scope,
    stem: &str,
    layout: &PathLayout,
    missing_hint: Option<String>,
    action: &str,
    edit: impl FnOnce(&mut Map<String, Value>) -> Result<T, String>,
) -> Result<(PathBuf, T), String> {
    let (path, mut root) = load_object(scope, stem, layout, missing_hint, action)?;

    let value = {
        let Value::Object(object) = &mut root else {
            return Err(trf!(
                "Not an alias file: {}",
                "不是别名文件：{}",
                path.display()
            ));
        };
        edit(object)?
    };

    store_object(&path, &root)?;

    Ok((path, value))
}
