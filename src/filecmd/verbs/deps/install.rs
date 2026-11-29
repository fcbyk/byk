//! `deps install` 的命令适配：计算位置后交给 `deps::apply`。

use std::path::Path;

use super::{deps_command, identity_of};
use crate::deps::Declaration;
use crate::deps::apply;
use crate::filecmd::spec::FileScope;
use crate::model::PathLayout;

pub(crate) fn install(
    scope: FileScope,
    stem: &str,
    target: &Path,
    layout: &PathLayout,
    decl: &Declaration,
    force: bool,
) -> Result<(), String> {
    let identity = identity_of(target, layout)?;
    let retry_hint = deps_command(scope, stem);
    let channel = crate::filecmd::special::config::channel(layout);
    apply::install_declaration(
        &identity.dir,
        &identity.key,
        identity.is_global,
        decl,
        force,
        channel,
        &retry_hint,
    )
}
