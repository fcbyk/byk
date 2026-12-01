//! 唯一读取和解析 byk.json 的模块：扫描、合并、校验、查找，
//! 以及文件契约、变量展开、继承与诊断。

pub(crate) mod declaration;
mod deps_dir;
mod diagnostic;
mod exact;
mod file_path;
mod format;
mod inherit;
mod lookup;
mod merge;
mod scan;
mod summary;
mod validate;
mod vars;

pub use crate::model::to_alias_definition;
pub(crate) use declaration::load_declaration;
pub(crate) use deps_dir::{DepsIdentity, deps_identity, deps_var};
pub use diagnostic::{Diagnostic, DiagnosticReport, Level};
pub use exact::{ExactLookup, load_file_by_key, parse_exact_syntax, resolve_exact_alias};
pub(crate) use format::{
    filter_invalid_keys, is_alias_value, is_meta_object, is_meta_only, is_valid_clone,
    is_valid_private, parse_clone, parse_paths, parse_priority, parse_private, to_alias_value,
    validate_filename,
};
pub(crate) use inherit::apply_inherited;
pub use lookup::{GroupView, LookupFailure, lookup, lookup_group};
pub use merge::{
    ScannedAliases, load_merged, load_merged_aliases_report, load_scanned_aliases,
    resolve_merged_key,
};
pub(crate) use scan::{follow_link, list_alias_files, load_document};
pub(crate) use summary::{alias_display_text, count_direct_aliases, node_summary};
pub use vars::{
    DEPS_DIR_VAR, DEPS_NPM_BIN_VAR, DEPS_PIP_BIN_VAR, FILE_DIR_VAR, PYTHON_VAR, VarTable,
    build_builtin_table, describe_issue, expand_document, expand_document_without_builtins,
    preprocess_vars,
};
pub(crate) use vars::{expand, expand_with, resolve_table_for};
