//! 把已校验的声明转换为确定的来源和落点。

use std::path::Path;

use super::parse::validate_asset_name;
use super::path::{
    foreign_path_error, is_drive_path, join_path, last_segment, normalize_url, split_scheme,
};
use crate::deps::types::{Declaration, DepEntry, Origin, PlannedAsset, path_to_slash};

// ── 计划层：URL 校验、文件名推导、落点与冲突 ────────────────────────────

/// 把条目变成绝对落点与绝对来源；冲突即报错。不检查目标是否已存在——
/// 那是执行期的事，计划要能在安装前完整打印。
///
/// 相对 `src` 在这里拼上文档目录，所以执行层拿到的永远是绝对地址：URL 交给
/// `curl`，本机路径交给 `fs::copy`。
pub(crate) fn plan_entries(
    decl: &Declaration,
    deps_dir: &Path,
    key: &str,
) -> Result<Vec<PlannedAsset>, String> {
    let files = &decl.files;
    let mut assets = Vec::with_capacity(files.len());

    for entry in files {
        let origin = resolve_src(entry, decl.doc_dir.as_deref())?;
        let name = match &entry.name {
            Some(name) => name.clone(),
            None if entry.extract => {
                return Err(format!(
                    "files[{}]: \"extract\" requires \"name\" to name the directory",
                    entry.index
                ));
            }
            None => derive_name(entry.index, &origin)?,
        };

        // 落点统一是 `<to>/<name>`：解压条目也用 `name` 命名目录，和普通文件同一套规则。
        let dest = deps_dir.join(entry.to.join("/")).join(&name);
        let label = {
            let to = entry.to.join("/");
            if to.is_empty() {
                format!("{key}/{name}")
            } else {
                format!("{key}/{to}/{name}")
            }
        };

        assets.push(PlannedAsset {
            index: entry.index,
            label,
            origin,
            dest,
            archive: entry.extract,
            exec: entry.exec,
        });
    }

    let refs: Vec<&PlannedAsset> = assets.iter().collect();
    check_conflicts(&refs)?;

    Ok(assets)
}

/// 落点两两不得相等或互为祖先目录：解压条目会整片替换一个目录，嵌套的落点会
/// 被它顺手吞掉或覆盖，装完也说不清谁归谁。
pub(crate) fn check_conflicts(assets: &[&PlannedAsset]) -> Result<(), String> {
    for (position, first) in assets.iter().enumerate() {
        for second in &assets[position + 1..] {
            if first.dest == second.dest {
                return Err(format!(
                    "files[{}]: target \"{}\" is already used by files[{}]",
                    second.index, second.label, first.index
                ));
            }
            if is_nested(&first.dest, &second.dest) {
                return Err(format!(
                    "files[{}]: target \"{}\" overlaps with files[{}] target \"{}\"",
                    second.index, second.label, first.index, first.label
                ));
            }
        }
    }
    Ok(())
}

fn is_nested(a: &Path, b: &Path) -> bool {
    a != b && (b.starts_with(a) || a.starts_with(b))
}

/// 条目的绝对来源：绝对地址原样使用，相对 `src` 拼上文档目录。
///
/// 盘符要先于 scheme 判定：`C:/x` 里的 `C:` 会被当成 scheme。两条路都不碰
/// 文件系统，只做词法归约。
fn resolve_src(entry: &DepEntry, doc_dir: Option<&Path>) -> Result<Origin, String> {
    let field = format!("files[{}]: \"src\"", entry.index);

    if is_drive_path(&entry.src) {
        return match Path::new(&entry.src).is_absolute() {
            true => Ok(Origin::File(Path::new(&entry.src).to_path_buf())),
            false => Err(foreign_path_error(&field, &entry.src)),
        };
    }
    if split_scheme(&entry.src).is_some() || Path::new(&entry.src).is_absolute() {
        return match split_scheme(&entry.src) {
            Some(_) => Ok(Origin::Url(normalize_url(&entry.src))),
            None => Ok(Origin::File(Path::new(&entry.src).to_path_buf())),
        };
    }

    let dir =
        doc_dir.ok_or_else(|| format!("{field}: a relative path needs the document directory"))?;
    Ok(Origin::File(join_path(&path_to_slash(dir), &entry.src)))
}

/// 没写 `name` 时从来源的末段推导。
fn derive_name(index: usize, origin: &Origin) -> Result<String, String> {
    let candidate = match origin {
        Origin::Url(url) => last_segment(url).unwrap_or_default().to_string(),
        Origin::File(path) => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    if candidate.is_empty() {
        let shown = origin.as_str();
        return Err(format!(
            "files[{index}]: cannot derive a file name from \"{shown}\"; set \"name\""
        ));
    }
    validate_asset_name(index, "name", &candidate)
        .map_err(|err| {
            err.replace(
                &format!("files[{index}]: \"name\""),
                &format!("files[{index}]: derived file name is invalid (\"{candidate}\")"),
            )
        })
        .map(|_| candidate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::Origin;
    use crate::deps::parse_deps;
    use crate::deps::types::path_to_slash;
    use serde_json::{Value, json};
    use std::path::PathBuf;

    fn parse(files: Value) -> Result<Declaration, String> {
        parse_deps(&json!({ "files": files }))
    }

    fn with_doc(mut decl: Declaration, dir: &Path) -> Declaration {
        decl.doc_dir = Some(dir.to_path_buf());
        decl
    }

    fn tmp_dir() -> PathBuf {
        tempfile::tempdir()
            .unwrap()
            .path()
            .join(".byk_deps")
            .join("t")
    }

    #[test]
    fn relative_src_needs_a_document_directory() {
        let decl = parse(json!(["../hhh.js"])).unwrap();
        let err = plan_entries(&decl, &tmp_dir(), "t").unwrap_err();
        assert!(err.contains("needs the document directory"), "{err}");
    }

    #[test]
    fn relative_src_joins_the_document_directory_and_climbs() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("proj");
        let dir = tmp_dir();
        let decl = with_doc(
            parse(json!(["../hhh.js", "bin/tool", {"src": "./cfg.json", "to": "etc"}])).unwrap(),
            &project,
        );

        let assets = plan_entries(&decl, &dir, "t").unwrap();

        assert_eq!(assets[0].origin, Origin::File(temp.path().join("hhh.js")));
        assert_eq!(assets[0].dest, dir.join("hhh.js"));
        assert_eq!(
            assets[1].origin,
            Origin::File(project.join("bin").join("tool"))
        );
        assert_eq!(assets[2].origin, Origin::File(project.join("cfg.json")));
        assert_eq!(assets[2].dest, dir.join("etc").join("cfg.json"));
    }

    #[test]
    fn absolute_src_ignores_the_document_directory() {
        let dir = tmp_dir();
        let decl = with_doc(
            parse(json!([
                "https://e.com/x.js",
                path_to_slash(&dir.join("tool"))
            ]))
            .unwrap(),
            Path::new("/other"),
        );

        let assets = plan_entries(&decl, &dir, "t").unwrap();

        assert_eq!(
            assets[0].origin,
            Origin::Url("https://e.com/x.js".to_string())
        );
        assert_eq!(assets[1].origin, Origin::File(dir.join("tool")));
    }

    #[test]
    fn plan_derives_name_from_url() {
        let dir = tmp_dir();
        let decl = parse(json!(["https://e.com/dist/my-tool-1.4.tar.gz?token=x"])).unwrap();
        let assets = plan_entries(&decl, &dir, "t").unwrap();
        assert_eq!(assets[0].dest, dir.join("my-tool-1.4.tar.gz"));
        assert_eq!(assets[0].label, "t/my-tool-1.4.tar.gz");
        assert_eq!(
            assets[0].origin.as_str(),
            "https://e.com/dist/my-tool-1.4.tar.gz?token=x"
        );
    }

    #[test]
    fn plan_normalizes_dot_segments_in_url() {
        let dir = tmp_dir();
        let decl = parse(json!(["https://e.com/dist/../rel/tool"])).unwrap();
        let assets = plan_entries(&decl, &dir, "t").unwrap();
        assert_eq!(assets[0].origin.as_str(), "https://e.com/rel/tool");
    }

    #[test]
    fn plan_derive_failure_mentions_name() {
        let decl = parse(json!(["https://e.com/"])).unwrap();
        let err = plan_entries(&decl, &tmp_dir(), "t").unwrap_err();
        assert!(err.contains("set \"name\""), "{err}");
    }

    #[test]
    fn plan_extract_dest_is_the_named_directory() {
        let dir = tmp_dir();
        let decl = parse(json!([{
            "src": "https://e.com/b.tar.gz", "to": "opt", "name": "pkg", "extract": true
        }]))
        .unwrap();
        let assets = plan_entries(&decl, &dir, "t").unwrap();
        assert_eq!(assets[0].dest, dir.join("opt").join("pkg"));
        assert!(assets[0].archive);
        assert_eq!(assets[0].label, "t/opt/pkg");
    }

    #[test]
    fn plan_extract_without_to_lands_at_the_root_named_by_name() {
        let dir = tmp_dir();
        let decl =
            parse(json!([{"src": "https://e.com/b.tar.gz", "name": "pkg", "extract": true}]))
                .unwrap();
        let assets = plan_entries(&decl, &dir, "t").unwrap();
        assert_eq!(assets[0].dest, dir.join("pkg"));
        assert_eq!(assets[0].label, "t/pkg");
    }

    #[test]
    fn plan_rejects_nested_targets() {
        let dir = tmp_dir();
        let decl = parse(json!([
            {"src": "https://e.com/b.tar.gz", "to": "dist", "name": "pkg", "extract": true},
            {"src": "https://e.com/README", "to": "dist/pkg", "name": "README"}
        ]))
        .unwrap();

        let err = plan_entries(&decl, &dir, "t").unwrap_err();
        assert!(err.contains("overlaps"), "{err}");

        // 同一目录本身也可能合法地并存：外层是解压目录，内层不再是它的子项
        let ok = parse(json!([
            {"src": "https://e.com/b.tar.gz", "to": "dist", "name": "pkg", "extract": true},
            {"src": "https://e.com/README", "to": "docs", "name": "README"}
        ]))
        .unwrap();
        plan_entries(&ok, &dir, "t").unwrap();
    }

    #[test]
    fn plan_detects_clashes() {
        let decl =
            parse(json!(["https://e.com/a", {"src": "https://e.com/b", "name": "a"}])).unwrap();
        let err = plan_entries(&decl, &tmp_dir(), "t").unwrap_err();
        assert!(err.contains("already used by files[0]"), "{err}");
    }
}
