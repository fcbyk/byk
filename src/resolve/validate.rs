//! 扫描期校验：字段类型与 `--mode` 取值。
//!
//! 校验只产出诊断，不改动别名数据。

use std::path::Path;

use crate::i18n::{tr, trf};
use crate::model::{CommandMode, Description};
use crate::resolve::{Diagnostic, Level, is_valid_clone, is_valid_private};

/// 记录一条归属于扫描文件的诊断；链接目标的内部问题补上目标路径。
pub(super) fn push_doc_diagnostic(
    diagnostics: &mut Vec<Diagnostic>,
    level: Level,
    owner: &Path,
    doc: &Path,
    message: String,
) {
    let message = if doc != owner {
        trf!("{} (in {})", "{}（位于 {}）", message, doc.display())
    } else {
        message
    };
    diagnostics.push(Diagnostic {
        level,
        path: owner.to_path_buf(),
        message,
    });
}

/// 校验别名树里的字段类型；这些错误会被后续解析静默丢弃，所以必须在这里报告。
///
/// 在 `filter_invalid_keys` 之前调用，否则错误类型已经被过滤掉，无法诊断。
pub(super) fn validate_aliases(
    object: &serde_json::Map<String, serde_json::Value>,
    prefix: &str,
    doc: &Path,
    owner: &Path,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // prefix 是完整的点号 key；顶层从文件 key 开始。
    for (key, value) in object {
        if crate::resolve::is_metadata_key(key) {
            continue;
        }
        let path = format!("{}.{}", prefix, key);
        if let Some(reason) = invalid_key_reason(key) {
            push_doc_diagnostic(
                diagnostics,
                Level::Error,
                owner,
                doc,
                trf!(
                    "alias \"{}\": {}; ignored",
                    "别名 \"{}\"：{}；已忽略",
                    path,
                    reason
                ),
            );
            continue;
        }
        let serde_json::Value::Object(inner) = value else {
            if value.is_array()
                && let Some(issue) = command_array_issue(value)
            {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Error,
                    owner,
                    doc,
                    trf!(
                        "alias \"{}\": array command {}; alias ignored",
                        "别名 \"{}\": 数组命令{}；已忽略该别名",
                        path,
                        issue
                    ),
                );
            }
            continue;
        };
        let is_alias = inner.contains_key("--cmd");

        if is_alias {
            if let Some(cmd) = inner.get("--cmd") {
                if cmd.is_array() {
                    if let Some(issue) = command_array_issue(cmd) {
                        push_doc_diagnostic(
                            diagnostics,
                            Level::Error,
                            owner,
                            doc,
                            trf!(
                                "alias \"{}\": --cmd array {}; alias ignored",
                                "别名 \"{}\": --cmd 数组{}；已忽略该别名",
                                path,
                                issue
                            ),
                        );
                    }
                } else if !cmd.is_string() {
                    push_doc_diagnostic(
                        diagnostics,
                        Level::Error,
                        owner,
                        doc,
                        trf!(
                            "alias \"{}\": --cmd must be a string or an array of strings; alias ignored",
                            "别名 \"{}\": --cmd 必须是字符串或字符串数组；已忽略该别名",
                            path
                        ),
                    );
                }
            }
            if let Some(cwd) = inner.get("--cwd")
                && !cwd.is_string()
            {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Error,
                    owner,
                    doc,
                    trf!(
                        "alias \"{}\": --cwd must be a string; alias ignored",
                        "别名 \"{}\"：--cwd 必须是字符串；已忽略该别名",
                        path
                    ),
                );
            }
            if let Some(description) = inner.get("--desc")
                && Description::from_json(description).is_none()
            {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Error,
                    owner,
                    doc,
                    trf!(
                        "alias \"{}\": --desc must be a string or an object with `zh` / `en` strings; alias ignored",
                        "别名 \"{}\"：--desc 必须是字符串或含 `zh` / `en` 字符串的对象；已忽略该别名",
                        path
                    ),
                );
            }
            // 叶子互斥：既有 --cmd 又有普通子键 → --cmd 被忽略、节点降级为分组。
            if inner
                .keys()
                .any(|key| !crate::resolve::is_metadata_key(key))
            {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Error,
                    owner,
                    doc,
                    trf!(
                        "alias \"{}\": has both --cmd and child keys; --cmd ignored, treated as a group",
                        "别名 \"{}\"：同时有 --cmd 和子键；--cmd 已忽略，按分组处理",
                        path
                    ),
                );
            }
        } else {
            if let Some(cwd) = inner.get("--cwd")
                && !cwd.is_string()
            {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Warning,
                    owner,
                    doc,
                    trf!(
                        "group \"{}\": --cwd must be a string; ignored",
                        "分组 \"{}\"：--cwd 必须是字符串；已忽略",
                        path
                    ),
                );
            }

            if let Some(description) = inner.get("--desc")
                && Description::from_json(description).is_none()
            {
                push_doc_diagnostic(
                    diagnostics,
                    Level::Warning,
                    owner,
                    doc,
                    trf!(
                        "group \"{}\": --desc must be a string or an object with `zh` / `en` strings; ignored",
                        "分组 \"{}\"：--desc 必须是字符串或含 `zh` / `en` 字符串的对象；已忽略",
                        path
                    ),
                );
            }
        }

        if let Some(private) = inner.get("--private")
            && !is_valid_private(private)
        {
            push_doc_diagnostic(
                diagnostics,
                Level::Warning,
                owner,
                doc,
                trf!(
                    "\"{}\": --private must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); {} is treated as false",
                    "\"{}\"：--private 必须是布尔值（也接受数字与 true/false/yes/no/on/off/1/0 字符串）；{} 按 false 处理",
                    path,
                    private
                ),
            );
        }

        if let Some(clone) = inner.get("--clone")
            && !is_valid_clone(clone)
        {
            push_doc_diagnostic(
                diagnostics,
                Level::Warning,
                owner,
                doc,
                trf!(
                    "\"{}\": --clone must be a boolean (numbers and true/false/yes/no/on/off/1/0 strings are also accepted); {} is treated as true",
                    "\"{}\"：--clone 必须是布尔值（也接受数字与 true/false/yes/no/on/off/1/0 字符串）；{} 按 true 处理",
                    path,
                    clone
                ),
            );
        }

        if let Some(raw) = inner.get("--paths") {
            validate_paths_value(raw, &path, is_alias, doc, owner, diagnostics);
        }

        validate_aliases(inner, &path, doc, owner, diagnostics);
    }
}

/// 数组形式命令的问题：空数组、非法编号或非字符串元素。合法数组返回 `None`。
fn command_array_issue(raw: &serde_json::Value) -> Option<String> {
    let items = raw.as_array()?;
    if items.is_empty() {
        return Some(tr!("must not be empty", "不能为空").to_string());
    }
    let first = &items[0];
    if !first.is_number() {
        return items
            .iter()
            .any(|item| !item.is_string())
            .then(|| tr!("may contain only strings", "只能包含字符串").to_string());
    }
    let Some(mode) = first.as_i64().and_then(CommandMode::from_tag) else {
        return Some(trf!(
            "uses unsupported mode {} (only 0 and 1 are supported)",
            "使用了不支持的编号 {}（仅支持 0 和 1）",
            first
        ));
    };
    let rest = &items[1..];
    match mode {
        CommandMode::Join => {
            if rest.is_empty() {
                return Some(tr!("needs a command after mode 0", "编号 0 后缺少命令").to_string());
            }
            rest.iter().any(|item| !item.is_string()).then(|| {
                tr!(
                    "may contain only strings after mode 0",
                    "编号 0 之后只能包含字符串"
                )
                .to_string()
            })
        }
        CommandMode::Exec => {
            if rest.is_empty() {
                return Some(tr!("needs a program after mode 1", "编号 1 后缺少程序").to_string());
            }
            if rest.iter().any(|item| !item.is_string()) {
                return Some(
                    tr!(
                        "may contain only strings after mode 1",
                        "编号 1 之后只能包含字符串"
                    )
                    .to_string(),
                );
            }
            if rest[0].as_str() == Some("") {
                return Some(tr!("program must not be empty", "程序不能为空").to_string());
            }
            None
        }
    }
}

/// 扫描期不允许的 key：空格、`@`、`.`。过滤阶段会整条丢弃，所以先在这里报出来。
fn invalid_key_reason(key: &str) -> Option<&'static str> {
    if key.contains(' ') {
        Some(tr!("key contains a space", "键名含空格"))
    } else if key.contains('@') {
        Some(tr!("key contains `@`", "键名含 `@`"))
    } else if key.contains('.') {
        Some(tr!("key contains `.`", "键名含 `.`"))
    } else {
        None
    }
}

/// 分组 / 别名级 `--paths` 只认字符串数组；写错时告警并按「没写」继续继承。
fn validate_paths_value(
    raw: &serde_json::Value,
    path: &str,
    is_alias: bool,
    doc: &Path,
    owner: &Path,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let label = if is_alias {
        tr!("alias", "别名")
    } else {
        tr!("group", "分组")
    };
    let Some(items) = raw.as_array() else {
        push_doc_diagnostic(
            diagnostics,
            Level::Warning,
            owner,
            doc,
            trf!(
                "{} \"{}\": --paths must be an array of strings; ignored",
                "{} \"{}\"：--paths 必须是字符串数组；已忽略",
                label,
                path
            ),
        );
        return;
    };

    let dropped = items.iter().filter(|item| item.as_str().is_none()).count();
    if dropped > 0 {
        push_doc_diagnostic(
            diagnostics,
            Level::Warning,
            owner,
            doc,
            trf!(
                "{} \"{}\": --paths contains {} non-string {}; ignored",
                "{} \"{}\"：--paths 包含 {} 个非字符串{}；已忽略",
                label,
                path,
                dropped,
                if dropped == 1 {
                    tr!("entry", "条目")
                } else {
                    tr!("entries", "条目")
                }
            ),
        );
    }
}

/// `--mode` 只认三个值；写错时告警并回落 `normal`。
///
/// 必须在这里喊一声：把它拼成 `"interactiv"` 会让一条本该确认的危险命令
/// 直接执行，是「配置写了没生效」里后果最重的一种。
///
/// 只走 object：数组在 `filter_invalid_keys` 里本来就会被整段丢掉，
/// 里面的 `--mode` 属于死配置，不值得为它再递归一层。
pub(super) fn warn_invalid_modes(
    value: &serde_json::Value,
    doc: &Path,
    owner: &Path,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let serde_json::Value::Object(obj) = value else {
        return;
    };

    if let Some(raw) = obj.get("--mode")
        && !matches!(
            raw.as_str(),
            Some("normal") | Some("interactive") | Some("silent")
        )
    {
        push_doc_diagnostic(
            diagnostics,
            Level::Warning,
            owner,
            doc,
            trf!(
                "--mode must be one of normal|interactive|silent, got {} (treated as normal)",
                "--mode 必须是 normal|interactive|silent 之一，实际是 {}（按 normal 处理）",
                raw
            ),
        );
    }

    for child in obj.values() {
        warn_invalid_modes(child, doc, owner, diagnostics);
    }
}
