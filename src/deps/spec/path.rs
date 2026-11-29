//! URL 与本地路径的词法处理，以及 clone 时 `$deps.files[].src` 的冻结。

use std::path::{Path, PathBuf};

use crate::deps::types::{Origin, path_to_slash};

// ── URL 字面量：scheme 识别、点段归约、目录拼接 ─────────────────────────

/// `src` 的三种形态：绝对 http(s) URL、绝对本地路径、相对文档目录的路径。
///
/// 这里只做语法与平台形态校验；相对路径绑定文档目录、clone 期冻结都在计划层。
pub(super) fn check_src(index: usize, raw: &str) -> Result<(), String> {
    let field = format!("files[{index}]: \"src\"");

    // 盘符要先于 scheme 判定：`C:/x` 里的 `C:` 会被 split_scheme 当成 scheme
    if is_drive_path(raw) {
        return match Path::new(raw).is_absolute() {
            true => Ok(()),
            false => Err(foreign_path_error(&field, raw)),
        };
    }

    match split_scheme(raw) {
        Some((scheme, rest)) if is_http(scheme) => {
            if rest.starts_with("//") {
                Ok(())
            } else {
                Err(format!(
                    "{field} \"{raw}\" must contain \"//\" after the scheme; write https://host/path"
                ))
            }
        }
        Some((scheme, _)) => Err(format!(
            "{field}: unsupported scheme \"{scheme}\"; only http and https are supported"
        )),
        None => {
            if raw == "~" || raw.starts_with("~/") {
                return Err(format!(
                    "{field} must not start with \"~\"; write an absolute path or a path relative to the file"
                ));
            }
            if let Some(name) = pending_var(raw) {
                return Err(format!(
                    "{field} \"{raw}\" still contains \"${{{name}}}\" after expansion\nHint: define it in $var, or write a literal address"
                ));
            }
            check_local_shape(&field, raw)?;
            Ok(())
        }
    }
}

/// 识别 `scheme:` 前缀；冒号必须出现在第一个 `/` 之前。
pub(super) fn split_scheme(raw: &str) -> Option<(&str, &str)> {
    let colon = raw.find(':')?;
    let scheme = &raw[..colon];
    if scheme.is_empty() || scheme.contains('/') {
        return None;
    }

    let mut chars = scheme.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return None;
    }

    Some((scheme, &raw[colon + 1..]))
}

pub(super) fn is_http(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

/// 形如 `C:` 的 Windows 盘符路径。
pub(super) fn is_drive_path(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// 归约 URL 路径里的 `.` / `..` 段（RFC 3986 5.2.4），只动路径。
pub(super) fn normalize_url(url: &str) -> String {
    let Some((head, path, tail)) = split_url(url) else {
        return url.to_string();
    };
    format!("{head}{}{tail}", remove_dot_segments(path))
}

/// URL 路径的末段，用于推导文件名。
pub(super) fn last_segment(url: &str) -> Option<&str> {
    let (_, path, _) = split_url(url)?;
    path.rsplit('/').next()
}

/// 把相对路径拼到目录 URL 上。
///
/// 点段按 RFC 3986 归约，`..` 可以一路向上，越界止于主机根——URL 里这不算
/// 权限边界，来源目录本来就是作者掌控的地址。相对路径自带的 query / fragment
/// 原样保留。
pub(super) fn join_url(base: &str, rel: &str) -> String {
    let (head, path) = split_base(base);
    let (rel_path, rel_tail) = split_tail(rel);
    let joined = remove_dot_segments(&format!("{}/{rel_path}", path.trim_end_matches('/')));
    format!("{head}{joined}{rel_tail}")
}

/// 拆出 (scheme + authority, 路径)；没有路径的 `https://host` 按根处理。
fn split_base(url: &str) -> (&str, &str) {
    match split_url(url) {
        Some((head, path, _)) => (head, path),
        None => (url, "/"),
    }
}

/// 拆出 (路径, query/fragment)。
fn split_tail(raw: &str) -> (&str, &str) {
    match raw.find(['?', '#']) {
        Some(at) => (&raw[..at], &raw[at..]),
        None => (raw, ""),
    }
}

/// 文档 URL → 它所在的目录。
fn dir_url(doc_url: &str) -> String {
    let (head, path) = split_base(doc_url);
    match path.rfind('/') {
        Some(at) => format!("{head}{}", &path[..=at]),
        None => format!("{head}/"),
    }
}

// ── 本地路径字面量：`/` 分隔、词法归约、目录拼接 ────────────────────────

/// 词法归约 `.` 与 `..`：不碰文件系统，也不解析符号链接。
///
/// 越界止于根——`/a/../../x` 得到 `/x`，与 URL 侧 [`remove_dot_segments`]
/// 的口径一致。来源目录是自己掌控的路径，`..` 不构成权限边界。
fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 把相对路径拼到本地目录上，词法归约掉点段。
pub(super) fn join_path(base: &str, rel: &str) -> PathBuf {
    normalize_path(&Path::new(base).join(rel))
}

// ── src 冻结：clone 期把相对值变成绝对地址 ──────────────────────────────

/// 带盘符、但这台机器用不了的本地路径：`C:/x` 在 Unix 上不是绝对路径，
/// `C:x` 在 Windows 上是「当前目录」的相对形式——两边都指望不上。
pub(super) fn foreign_path_error(field: &str, text: &str) -> String {
    if cfg!(windows) {
        return format!(
            "{field} \"{text}\" has no directory after the drive; write C:/dir/ (a drive letter alone does not name a path)"
        );
    }
    format!(
        "{field} \"{text}\" is a Windows path; this build cannot use it\nHint: write the path for the system byk runs on"
    )
}

/// 本地路径字面量的公共前检：UNC 一律拒绝；Windows 上 `/sub` 这种没有盘符的
/// 根路径也拒绝——它挂在「当前盘」上，同一份配置换个工作目录就指向别处。
/// Unix 上 `/sub` 就是普通绝对路径，照收。
///
/// 只认相对路径与盘符开头的绝对路径，两边的含义才与工作目录无关。
pub(super) fn check_local_shape(field: &str, text: &str) -> Result<(), String> {
    if text.starts_with("//") {
        return Err(format!(
            "{field} must not start with \"//\"; network (UNC) paths are not supported"
        ));
    }
    if cfg!(windows) && text.starts_with('/') {
        return Err(format!(
            "{field} \"{text}\" has no drive letter; on Windows a \"/\"-rooted path hangs off the current drive\nHint: write a relative path, or an absolute path with a drive letter like C:/share/"
        ));
    }
    Ok(())
}

/// 冻结一条 `src`：变量必须已经展开，这里只决定它是 URL 还是本机路径。
///
/// - 绝对 http(s) URL：只做点段归约
/// - 绝对本地路径：保留原样
/// - 相对路径：本地来源按来源文件目录拼成绝对路径；远程来源按来源 URL 目录
///   拼成绝对 URL
///
/// 远程来源遇到本机绝对路径直接拒绝。这是“从网上 clone 来的文件读不了本机文件”
/// 的唯一检查点：`src` 一旦落盘就是最终形态，不会再回到目标文件的目录去解析。
pub(crate) fn freeze_src(src: &str, origin: &Origin) -> Result<String, String> {
    let field = "\"$deps.files.src\"";

    if src == "~" || src.starts_with("~/") {
        return Err(format!(
            "{field} must not start with \"~\"; a clone cannot resolve a home path"
        ));
    }

    if is_drive_path(src) {
        return match origin {
            Origin::File(_) if Path::new(src).is_absolute() => Ok(src.to_string()),
            Origin::File(_) => Err(foreign_path_error(field, src)),
            Origin::Url(_) => Err(remote_local_error(src)),
        };
    }

    match split_scheme(src) {
        Some((scheme, rest)) if is_http(scheme) => {
            if !rest.starts_with("//") {
                return Err(format!(
                    "{field} \"{src}\" must contain \"//\" after the scheme; write https://host/path"
                ));
            }
            Ok(normalize_url(src))
        }
        Some((scheme, _)) => Err(format!(
            "{field} uses unsupported scheme \"{scheme}\"; only http and https are supported"
        )),
        None => {
            check_local_shape(field, src)?;
            if Path::new(src).is_absolute() {
                return match origin {
                    Origin::File(_) => Ok(src.to_string()),
                    Origin::Url(_) => Err(remote_local_error(src)),
                };
            }
            match origin {
                Origin::Url(url) => Ok(join_url(&dir_url(url), src)),
                Origin::File(path) => {
                    let dir = path.parent().ok_or_else(|| {
                        format!(
                            "Cannot freeze {field}: {} has no parent directory",
                            path.display()
                        )
                    })?;
                    Ok(path_to_slash(&join_path(&path_to_slash(dir), src)))
                }
            }
        }
    }
}

fn remote_local_error(src: &str) -> String {
    format!(
        "\"{src}\" is a local path; a remote source only accepts http(s) URLs or paths relative to the source\nHint: point src at an http(s) URL, or clone from the file on disk"
    )
}

/// 展开后仍留在字符串里的第一个 `${name}`。
///
/// 变量没定义时 `crate::resolve::vars::expand` 原样保留 `${name}`，
/// 于是 src 会停在一个半成品形态上；报错时点出名字，比说“不是 URL”有用。
pub(crate) fn pending_var(text: &str) -> Option<&str> {
    let start = text.find("${")? + 2;
    let end = text[start..].find('}')? + start;
    Some(&text[start..end])
}

/// 拆成 (scheme + authority, 路径, query/fragment)。
fn split_url(url: &str) -> Option<(&str, &str, &str)> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let path_at = rest.find('/')?;
    let path_start = scheme_end + path_at;
    let after = &url[path_start..];
    let tail_at = after.find(['?', '#']).unwrap_or(after.len());
    Some((&url[..path_start], &after[..tail_at], &after[tail_at..]))
}

fn remove_dot_segments(path: &str) -> String {
    let mut input = path.to_string();
    let mut output = String::new();

    let pop = |output: &mut String| {
        if let Some(at) = output.rfind('/') {
            output.truncate(at);
        }
    };

    while !input.is_empty() {
        if let Some(rest) = input.strip_prefix("../") {
            input = rest.to_string();
        } else if let Some(rest) = input.strip_prefix("./") {
            input = rest.to_string();
        } else if let Some(rest) = input.strip_prefix("/./") {
            input = format!("/{rest}");
        } else if input == "/." {
            input = "/".to_string();
        } else if let Some(rest) = input.strip_prefix("/../") {
            input = format!("/{rest}");
            pop(&mut output);
        } else if input == "/.." {
            input = "/".to_string();
            pop(&mut output);
        } else if input == "." || input == ".." {
            input.clear();
        } else {
            let start = usize::from(input.starts_with('/'));
            let at = input[start..]
                .find('/')
                .map(|at| start + at)
                .unwrap_or(input.len());
            output.push_str(&input[..at]);
            input = input[at..].to_string();
        }
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn join_path_climbs_and_stops_at_the_root() {
        assert_eq!(join_path("/a/b/", "../x"), PathBuf::from("/a/x"));
        assert_eq!(join_path("/a/b/", "./x/./y"), PathBuf::from("/a/b/x/y"));
        assert_eq!(join_path("/a/b/", "../../../../x"), PathBuf::from("/x"));
    }

    #[test]
    fn last_segment_ignores_query() {
        assert_eq!(
            last_segment("https://e.com/a/b.tar.gz?x=1#f"),
            Some("b.tar.gz")
        );
        assert_eq!(last_segment("https://e.com"), None);
    }

    #[test]
    fn remove_dot_segments_follows_rfc() {
        assert_eq!(remove_dot_segments("/a/b/../c"), "/a/c");
        assert_eq!(remove_dot_segments("/a/./b"), "/a/b");
        assert_eq!(remove_dot_segments("/../x"), "/x");
        assert_eq!(remove_dot_segments("/a/../../b"), "/b");
    }

    #[test]
    fn join_url_treats_base_as_a_directory() {
        let base = "https://e.com/a/b/";
        assert_eq!(join_url(base, "tool"), "https://e.com/a/b/tool");
        assert_eq!(join_url(base, "../x.js"), "https://e.com/a/x.js");
        assert_eq!(join_url(base, "./x/./y"), "https://e.com/a/b/x/y");
        assert_eq!(join_url(base, ""), "https://e.com/a/b/");

        // 越界止于根，不会吐出畸形地址
        assert_eq!(join_url(base, "../../../../x"), "https://e.com/x");
        // 没有路径的 base 按根处理
        assert_eq!(join_url("https://e.com", "x"), "https://e.com/x");
    }

    #[test]
    fn dir_url_drops_the_document_name() {
        assert_eq!(
            dir_url("https://e.com/sdsd/asfdsg/qwe/we/aa.byk.json"),
            "https://e.com/sdsd/asfdsg/qwe/we/"
        );
        assert_eq!(dir_url("https://e.com/a/b/"), "https://e.com/a/b/");
        assert_eq!(dir_url("https://e.com"), "https://e.com/");
    }

    // ---------- freeze_src ----------

    const DOC: &str = "https://hello.com/sdsd/asfdsg/qwe/we/aa.byk.json";

    fn remote() -> Origin {
        Origin::Url(DOC.to_string())
    }

    fn local(dir: &std::path::Path) -> Origin {
        Origin::File(dir.join("x.byk.json"))
    }

    #[test]
    fn freeze_joins_relative_sources_into_urls() {
        assert_eq!(
            freeze_src("tool", &remote()).unwrap(),
            "https://hello.com/sdsd/asfdsg/qwe/we/tool"
        );
        assert_eq!(
            freeze_src("../x.js", &remote()).unwrap(),
            "https://hello.com/sdsd/asfdsg/qwe/x.js"
        );
        // 越界止于主机根
        assert_eq!(
            freeze_src("../../../../x", &remote()).unwrap(),
            "https://hello.com/x"
        );
    }

    #[test]
    fn freeze_keeps_absolute_urls_and_normalizes_them() {
        assert_eq!(
            freeze_src("https://cdn.example.com/a/../b/", &remote()).unwrap(),
            "https://cdn.example.com/b/"
        );
        assert_eq!(
            freeze_src("https://cdn.example.com/x?t=1", &local(Path::new("/tmp"))).unwrap(),
            "https://cdn.example.com/x?t=1"
        );
    }

    #[test]
    fn freeze_joins_relative_sources_into_local_paths() {
        let temp = tempfile::tempdir().unwrap();
        let origin = local(temp.path());
        let want = path_to_slash(&join_path(&path_to_slash(temp.path()), "bin/tool"));

        assert_eq!(freeze_src("./bin/tool", &origin).unwrap(), want);
    }

    #[test]
    fn freeze_keeps_local_absolute_paths() {
        let temp = tempfile::tempdir().unwrap();
        let path = path_to_slash(&temp.path().join("tool"));

        assert_eq!(freeze_src(&path, &local(temp.path())).unwrap(), path);
    }

    #[test]
    fn freeze_rejects_local_paths_from_a_remote_source() {
        let temp = tempfile::tempdir().unwrap();
        for bad in [
            path_to_slash(&temp.path().join("tool")),
            "~/tool".to_string(),
            "https:/e.com/x".to_string(),
            "ftp://e.com/x".to_string(),
        ] {
            let err = freeze_src(&bad, &remote()).unwrap_err();
            assert!(
                err.contains("local path")
                    || err.contains("must not start with \"~\"")
                    || err.contains("must contain \"//\"")
                    || err.contains("unsupported scheme"),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn freeze_rejects_foreign_drive_paths() {
        if cfg!(windows) {
            return;
        }
        let err = freeze_src("C:/tool", &local(Path::new("/tmp"))).unwrap_err();
        assert!(err.contains("Windows path"), "{err}");
    }
}
