//! `$deps` 的纯逻辑：声明解析、计划、布局与路径。
//!
//! 本子模块不 import 项目内其他模块；所有输入都是已展开的数据或路径参数。

mod layout;
mod parse;
mod path;
mod plan;

use std::path::Path;

use serde_json::Value;

use super::types::{Base, Declaration, Origin, path_to_slash};

pub(crate) use layout::{
    NODE_MODULES, VENV_DIR, deps_dir, deps_dir_var, node_modules_bin, venv_bin,
};
pub(crate) use parse::parse_deps;
pub(crate) use path::{freeze_local_base, freeze_remote_base};
pub(crate) use plan::plan_entries;

/// 缺省 `$deps.base` 的解析基准：文档自己所在的目录，与本地 clone 的冻结口径一致。
///
/// 只在声明了相对 `src` 时补。全是绝对地址时 `base` 无关紧要，保持 `None`
/// 也让 `deps status` 不多出一行与安装无关的 Base。
pub(crate) fn fill_default_base(decl: &mut Declaration, doc: &Path) {
    let has_relative = decl
        .files
        .iter()
        .any(|entry| path::split_scheme(&entry.src).is_none());
    if decl.base.is_some() || !has_relative {
        return;
    }
    let dir = match doc.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        Some(dir) => path::as_dir_path(&path_to_slash(dir)),
        None => ".".to_string(),
    };
    decl.base = Some(Base::Dir(dir));
}

/// 按来源冻结 `$deps.base`；返回新写入的 base（没变或没有 `$deps` 时为 `None`）。
pub(crate) fn freeze_base(root: &mut Value, origin: &Origin) -> Result<Option<String>, String> {
    let Some(object) = root.get_mut("$deps").and_then(Value::as_object_mut) else {
        return Ok(None);
    };
    let current = object.get("base").cloned();
    let base = match origin {
        Origin::Url(url) => freeze_remote_base(current.as_ref(), url)?,
        Origin::File(path) => freeze_local_base(current.as_ref(), path)?,
    };
    if current.as_ref().and_then(Value::as_str) == Some(base.as_str()) {
        return Ok(None);
    }
    object.insert("base".to_string(), Value::String(base.clone()));
    Ok(Some(base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn doc() -> PathBuf {
        PathBuf::from("/tmp/proj/x.byk.json")
    }

    #[test]
    fn default_base_is_the_document_directory() {
        let mut decl = parse_deps(&json!({"files": ["./tool"]})).unwrap();

        fill_default_base(&mut decl, &doc());

        assert_eq!(decl.base, Some(Base::Dir("/tmp/proj/".to_string())));
    }

    #[test]
    fn absolute_srcs_keep_base_unset() {
        let mut decl = parse_deps(&json!({"files": ["https://e.com/x"]})).unwrap();

        fill_default_base(&mut decl, &doc());

        assert_eq!(decl.base, None);
    }
}
