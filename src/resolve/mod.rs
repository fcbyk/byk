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
pub(crate) use deps_dir::deps_dir;
pub use diagnostic::{Diagnostic, DiagnosticReport, Level};
pub(crate) use format::{
    filter_invalid_keys, is_alias_value, is_command_array, is_meta_object, is_meta_only,
    is_metadata_key, is_valid_clone, is_valid_private, normalize_command_arrays, parse_clone,
    parse_paths, parse_private, parse_untrust, relative_sequence_paths, sequence_command_paths,
    to_alias_value, validate_filename,
};
pub(crate) use inherit::apply_inherited;
pub use lookup::{GroupView, LookupFailure, LookupMatch, lookup, lookup_group, lookup_scoped};
#[cfg(test)]
pub(crate) use merge::load_merged_aliases_report_at;
pub use merge::{
    LoadedAliases, ScannedAliases, load_merged, load_merged_aliases_report, load_scanned_aliases,
};
pub(crate) use scan::list_alias_files;
pub use scope::load_scope_file;
pub(crate) use scope::{invalid_stem_message, parse_scope, scope_error};
#[cfg(test)]
pub(crate) use summary::render_command;
pub(crate) use summary::{alias_display_text, count_direct_aliases, node_summary};
pub(crate) use vars::expand_with;
pub(crate) use vars::inject_file_vars;
pub use vars::{
    FILE_DIR_VAR, HOME_VAR, VarTable, build_builtin_table, describe_issue, expand_document,
    preprocess_vars,
};
