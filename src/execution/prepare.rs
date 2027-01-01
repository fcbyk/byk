//! 执行前准备：只解析，不执行。
//!
//! `execute_alias` 与 `api::resolve` 共用这里的规则，保证
//! `byk .preview` 的结果与真正执行时的命令、cwd、PATH 完全一致。

use std::path::PathBuf;

use crate::model::{Command, Description, Mode, ResolvedAlias};
use crate::utils::path::resolve_working_dir;
use crate::utils::quote;

use super::environment::{absolutize_paths, build_path_prefixes, resolve_runtime_paths};
use super::placeholder::{parse_alias_arguments_with_mapping, resolve_exec_argv};

/// 别名的解析结果（只解析、不执行），供 `byk .preview` 使用。
#[derive(Debug, Clone)]
pub(crate) struct ResolvedCommand {
    /// 最终命令：非交互别名已按参数解析占位符，交互别名为未解析模板；
    /// 直接执行别名是按 shell 规则引用的展示文本；顺序执行别名为 `None`
    pub(crate) command: Option<String>,
    /// 直接执行别名的 argv；shell 别名与顺序执行别名为 `None`
    pub(crate) argv: Option<Vec<String>>,
    /// 顺序执行别名的目标路径列表；其他别名为 `None`
    pub(crate) sequence: Option<Vec<String>>,
    /// 解析后的工作目录（`--cwd` + `~` 展开 + 相对路径已解析）
    pub(crate) cwd: PathBuf,
    /// 需要前置到 PATH 的目录列表（`--paths` 展开后的结果，已绝对化）
    pub(crate) paths: Vec<String>,
    /// 执行方式：`normal` / `interactive` / `silent`
    pub(crate) mode: Mode,
    /// 别名描述
    pub(crate) description: Option<String>,
}

/// 解析别名但不执行：产出最终命令、工作目录与 PATH 前缀。解析逻辑与
/// `execute_alias` 共用，保证 `preview` 的结果与实际执行一致。
///
/// 交互别名在无终端下确定不了占位符值，原样返回模板并置 `mode = "interactive"`，
/// 由调用方（插件）决定回退到 byk 还是自行交互。
pub(crate) fn prepare(resolved: &ResolvedAlias, args: &[String]) -> ResolvedCommand {
    let definition = &resolved.definition;

    // 相对 --paths 以配置文件所在目录为基准，与 execute_alias 保持一致
    let config_dir = resolved.source_path.as_deref().and_then(|p| p.parent());
    let working_dir = resolve_working_dir(definition.cwd.as_deref(), config_dir);
    // ${cwd_node_bin} 依赖工作目录，扫描期展开不了，这里再换成绝对路径
    let runtime_paths = resolve_runtime_paths(&resolved.paths, &working_dir);
    let custom_paths = absolutize_paths(&runtime_paths, config_dir);
    let paths = build_path_prefixes(&working_dir, &custom_paths);

    let (command, argv, sequence) = match &definition.command {
        Command::Exec(template) => {
            let argv = resolve_exec_argv(template, args);
            (Some(quote::join(&argv)), Some(argv), None)
        }
        Command::Shell(command) if definition.mode == Mode::Interactive => {
            (Some(command.clone()), None, None)
        }
        Command::Shell(command) => (
            Some(parse_alias_arguments_with_mapping(command, args, &[]).0),
            None,
            None,
        ),
        Command::Sequence(paths) => (None, None, Some(paths.clone())),
    };

    ResolvedCommand {
        command,
        argv,
        sequence,
        cwd: working_dir,
        paths,
        mode: definition.mode,
        description: definition
            .description
            .as_ref()
            .and_then(Description::text)
            .map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::to_alias_definition;

    fn resolved_str(cmd: &str) -> ResolvedAlias {
        use crate::model::AliasValue;
        ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Str(cmd.into())),
            source: "work@t".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        }
    }

    #[test]
    fn resolve_simple_string() {
        let rc = prepare(&resolved_str("echo hi"), &[]);
        assert_eq!(rc.command.as_deref(), Some("echo hi"));
        assert_eq!(rc.mode, Mode::Normal);
        assert!(rc.description.is_none());
        assert!(rc.cwd.is_absolute());
        assert!(rc.paths.is_empty());
    }

    #[test]
    fn resolve_placeholder_with_args() {
        let rc = prepare(
            &resolved_str("echo {name}"),
            &["name".into(), "Alice".into()],
        );
        assert_eq!(rc.command.as_deref(), Some("echo Alice"));
        assert_eq!(rc.mode, Mode::Normal);
    }

    #[test]
    fn resolve_interactive_returns_template() {
        use crate::model::AliasValue;
        let resolved = ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Meta {
                cmd: "deploy --env {env}".into(),
                cwd: None,
                mode: Some(Mode::Interactive),
                description: Some(Description::Plain("部署".into())),
            }),
            source: "work@t".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        };
        let rc = prepare(&resolved, &[]);
        assert_eq!(rc.mode, Mode::Interactive);
        assert_eq!(rc.command.as_deref(), Some("deploy --env {env}"));
        assert_eq!(rc.description.as_deref(), Some("部署"));
    }

    #[test]
    fn resolve_carries_silent() {
        use crate::model::AliasValue;
        let resolved = ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Meta {
                cmd: "echo quiet".into(),
                cwd: None,
                mode: Some(Mode::Silent),
                description: None,
            }),
            source: "work@t".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        };
        let rc = prepare(&resolved, &[]);
        assert_eq!(rc.mode, Mode::Silent);
    }

    #[test]
    fn resolve_meta_cwd_and_paths() {
        use crate::model::AliasValue;
        let dir = tempfile::tempdir().unwrap();

        let resolved = ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Meta {
                cmd: "make".into(),
                cwd: Some(dir.path().to_string_lossy().into_owned()),
                mode: None,
                description: None,
            }),
            source: "work@t".into(),
            source_path: None,
            paths: vec![dir.path().to_string_lossy().into_owned()],
            untrusted: false,
        };

        let rc = prepare(&resolved, &[]);
        assert_eq!(rc.command.as_deref(), Some("make"));
        assert_eq!(rc.mode, Mode::Normal);
        assert_eq!(rc.cwd, dir.path());
        assert_eq!(rc.paths, vec![dir.path().to_string_lossy().into_owned()]);
    }

    #[test]
    fn resolve_cwd_node_bin_uses_resolved_working_dir() {
        use crate::model::AliasValue;
        let dir = tempfile::tempdir().unwrap();
        let nm_bin = dir.path().join("node_modules").join(".bin");
        std::fs::create_dir_all(&nm_bin).unwrap();

        let resolved = ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Meta {
                cmd: "make".into(),
                cwd: Some(dir.path().to_string_lossy().into_owned()),
                mode: None,
                description: None,
            }),
            source: "work@t".into(),
            source_path: None,
            paths: vec!["${cwd_node_bin}".into()],
            untrusted: false,
        };

        let rc = prepare(&resolved, &[]);
        assert_eq!(rc.paths, vec![nm_bin.to_string_lossy().into_owned()]);
    }

    #[test]
    fn resolve_exec_array_returns_argv_and_rendered_command() {
        use crate::model::AliasValue;
        let resolved = ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Exec(vec![
                "cargo".into(),
                "run".into(),
                "--release".into(),
            ])),
            source: "work@t".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        };
        let rc = prepare(&resolved, &["ignored".into()]);
        assert_eq!(
            rc.argv,
            Some(vec!["cargo".into(), "run".into(), "--release".into()])
        );
        assert_eq!(rc.command.as_deref(), Some("cargo run --release"));
        assert_eq!(rc.mode, Mode::Normal);
    }

    #[test]
    fn resolve_sequence_array_returns_paths_without_command() {
        use crate::model::AliasValue;
        let resolved = ResolvedAlias {
            definition: to_alias_definition(&AliasValue::Sequence(vec![
                "dev.lint".into(),
                "dev.test".into(),
            ])),
            source: "work@t".into(),
            source_path: None,
            paths: Vec::new(),
            untrusted: false,
        };
        let rc = prepare(&resolved, &[]);
        assert!(rc.command.is_none());
        assert!(rc.argv.is_none());
        assert_eq!(
            rc.sequence,
            Some(vec!["dev.lint".into(), "dev.test".into()])
        );
        assert_eq!(rc.mode, Mode::Normal);
    }
}
