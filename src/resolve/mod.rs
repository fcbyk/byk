//! 唯一读取和解析 byk.json 的模块：扫描、合并、校验、查找，
//! 以及文件契约、变量展开、继承与诊断。

mod deps_dir;
mod diagnostic;
mod file_path;
mod format;
mod inherit;
mod lookup;
mod merge;
mod scan;
mod scope;
mod summary;
mod validate;
mod vars;

pub use crate::model::to_alias_definition;
pub use diagnostic::{Diagnostic, DiagnosticReport, Level};
pub(crate) use format::{
    filter_invalid_keys, is_alias_value, is_meta_object, is_metadata_key, is_valid_private,
    normalize_command_arrays, parse_paths, parse_private, relative_sequence_paths,
    sequence_command_paths, to_alias_value, validate_filename,
};
pub(crate) use inherit::apply_inherited;
pub use lookup::{GroupView, LookupFailure, LookupMatch, lookup, lookup_group, lookup_scoped};
#[cfg(test)]
pub(crate) use merge::load_merged_aliases_report_at;
pub use merge::{
    LoadedAliases, ScannedAliases, load_merged, load_merged_aliases_report, load_tapped_scanned,
    scan_alias_dir,
};
pub(crate) use scope::{is_bare_scope_arg, resolve_alias_file_path};
pub use scope::{load_scope_file, resolve_scope_arg};
#[cfg(test)]
pub(crate) use summary::render_command;
pub(crate) use summary::{alias_display_text, count_direct_aliases, node_summary};
pub(crate) use vars::inject_file_vars;
pub use vars::{VarTable, build_builtin_table, describe_issue, preprocess_vars};
