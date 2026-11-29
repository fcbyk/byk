//! `deps`：安装、卸载或查看别名文件声明的依赖。
//!
//! 语法为 `<scope><stem> deps <verb>`，verb 取 `install` / `uninstall` / `status`
//! 之一，也认无歧义前缀；不带 verb 等于 `status`。依赖目录跟着**目标文件**走：
//! 全局目录里的文件落在 `~/.byk/deps/global@<stem>/`，其余落在
//! `<文件所在目录>/.byk/deps/work@<stem>/`。链接文件没有自己的依赖目录，它继承目标的。

mod install;
mod parse;
mod status;

use std::path::{Path, PathBuf};

use crate::deps::Declaration;
use crate::deps::apply;
use crate::filecmd::io::path::resolve_target;
use crate::filecmd::prompt;
use crate::filecmd::prompt::Confirmation;
use crate::filecmd::spec::FileScope;
use crate::model::PathLayout;
use crate::model::build_file_key;
use crate::resolve::{
    DepsIdentity, Diagnostic, Level, build_builtin_table, deps_identity, load_declaration,
};

use self::parse::{Action, parse_args};

pub(crate) use install::install;
use status::status;

#[derive(Debug)]
pub(crate) enum Outcome {
    /// 安装完成；输出已由 install 自己打完，调用方无需再报。
    Installed,
    Removed {
        dir: PathBuf,
    },
    /// 只读状态：文本写 stdout，方便管道。
    Status(String),
    Cancelled,
    Mismatch,
}

pub(crate) fn run(
    scope: FileScope,
    stem: &str,
    args: &[String],
    layout: &PathLayout,
) -> Result<Outcome, String> {
    match parse_args(args)? {
        Action::Status => status(scope, stem, layout),
        Action::Install { force } => {
            let (target, declared) = declaration(scope, stem, layout)?;
            let decl = declared.ok_or_else(|| no_declaration(&target))?;
            install(scope, stem, &target, layout, &decl, force)?;
            Ok(Outcome::Installed)
        }
        Action::Uninstall { yes } => {
            let (target, _) = declaration(scope, stem, layout)?;
            let identity = identity_of(&target, layout)?;
            uninstall(scope, stem, &identity.dir, identity.is_global, yes)
        }
    }
}

/// 提示里那条可复制的命令：`global@hello deps install` / `work@hello deps install`。
fn deps_command(scope: FileScope, stem: &str) -> String {
    format!(
        "byk {} deps install",
        build_file_key(stem, scope.is_global())
    )
}

fn identity_of(target: &Path, layout: &PathLayout) -> Result<DepsIdentity, String> {
    deps_identity(target, layout).ok_or_else(|| format!("Not an alias file: {}", target.display()))
}

/// 读 `$deps`；`None` 表示文件没有这个字段。链接会跟随到目标。
///
/// 返回值里的路径是**最终文档**（链接已跟随），依赖目录按它定位。
pub(crate) fn declaration(
    scope: FileScope,
    stem: &str,
    layout: &PathLayout,
) -> Result<(PathBuf, Option<Declaration>), String> {
    let target = resolve_target(scope, stem, layout)?;
    if !target.is_file() {
        return Err(format!("File not found: {}", target.display()));
    }

    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let vars = build_builtin_table(
        &layout.root_dir,
        &std::env::current_dir().unwrap_or_default(),
    );

    let (doc, declared) = load_declaration(&target, &vars, layout, &mut diagnostics)?;
    print_warnings(&diagnostics);
    Ok((doc, declared))
}

fn no_declaration(target: &Path) -> String {
    format!(
        "This file declares no \"$deps\": {}\nHint: add a \"$deps\" object with a \"files\", \"pip\" or \"npm\" array",
        target.display()
    )
}

/// 诊断的收口：warning 打到 stderr。
fn print_warnings(diagnostics: &[Diagnostic]) {
    for item in diagnostics {
        if item.level == Level::Warning {
            eprintln!("Warning: {}", item.message);
        }
    }
}

// ── uninstall ───────────────────────────────────────────────────────────

fn uninstall(
    scope: FileScope,
    stem: &str,
    deps_dir: &Path,
    is_global: bool,
    yes: bool,
) -> Result<Outcome, String> {
    if !deps_dir.is_dir() {
        return Err(format!(
            "No dependencies installed for {}{}: {}",
            scope.token(),
            stem,
            deps_dir.display()
        ));
    }

    if !yes {
        prompt::require_tty(deps_dir, "uninstall")?;
        match prompt::confirm(
            deps_dir,
            stem,
            "This will permanently remove the dependency directory:",
            None,
        )? {
            Confirmation::Confirmed => {}
            Confirmation::Cancelled => return Ok(Outcome::Cancelled),
            Confirmation::Mismatch => return Ok(Outcome::Mismatch),
        }
    }

    apply::remove_all(deps_dir, is_global)?;

    Ok(Outcome::Removed {
        dir: deps_dir.to_path_buf(),
    })
}

// ── 联动：rename / destroy / link 对依赖目录的处理 ──────────────────────

/// `rename` 成功后把依赖目录一起改名；链接文件不搬（依赖属于目标），目录不存在时静默跳过。
pub(crate) fn rename_dir(from: &Path, to: &Path, layout: &PathLayout) {
    let (Some(from), Some(to)) = (deps_identity(from, layout), deps_identity(to, layout)) else {
        return;
    };
    apply::rename_dir(&from.dir, &to.dir);
}

/// `destroy` 成功后删除依赖目录；链接文件不删（依赖属于目标），目录不存在时静默跳过。
pub(crate) fn remove_dir(path: &Path, layout: &PathLayout) {
    let Some(identity) = deps_identity(path, layout) else {
        return;
    };
    apply::remove_dir(&identity.dir, identity.is_global);
}
