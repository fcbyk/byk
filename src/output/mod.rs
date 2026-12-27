//! 终端输出：帮助页、分组页、路径报告与版本页。
//!
//! 页面只接收数据，排版集中在这里；命令模块不直接拼整页文本。

mod banner;
pub(crate) mod help;
pub(crate) mod list;
pub(crate) mod page;
pub(crate) mod paths;
pub(crate) mod table;
pub(crate) mod version;
