//! `$deps` 的数据模型；这些类型在解析、计划和同步清单之间共享。

use std::path::{Path, PathBuf};

/// 展示与清单共用的路径字面量：统一使用 `/` 分隔，Windows 也一样。
pub(crate) fn path_to_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// 一份完整的 `$deps` 声明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// 文档所在目录：把相对 `src` 变成绝对地址的唯一锚点，不落盘。
    pub(crate) doc_dir: Option<PathBuf>,
    pub(crate) files: Vec<DepEntry>,
    /// pip 包声明（PEP 508/440 规格字符串），装进专属目录的虚拟环境。
    pub(crate) pip: Vec<String>,
    /// npm 包声明（包名 + 可选版本约束），装进专属目录的 node_modules。
    pub(crate) npm: Vec<String>,
}

/// 一个依赖条目：语法层校验后的产物，不碰文件系统。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DepEntry {
    pub(crate) index: usize,
    /// 绝对 http(s) URL、绝对本地路径，或相对文档目录的路径（计划期拼接）。
    pub(crate) src: String,
    /// 相对专属目录的子目录段，空切片表示根。
    pub(crate) to: Vec<String>,
    /// 落点文件名；缺省从 `src` 推导。
    pub(crate) name: Option<String>,
    /// 把 `src` 当压缩包解压到 `to`，而不是落盘压缩包本身。
    pub(crate) extract: bool,
    /// 非 Windows 补 `chmod 755`。
    pub(crate) exec: bool,
    /// 顶层别名 key：删除该 key 时顺带删掉这条资产。
    ///
    /// 不参与安装与清单；多个别名共用的资产不写这个字段。
    pub(crate) owner: Option<String>,
}

/// 计划层产物：绝对落点已确定。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedAsset {
    pub(crate) index: usize,
    /// 展示用标签：`<key>/<to>/<name>`。
    pub(crate) label: String,
    /// 解析后的绝对来源。
    pub(crate) origin: Origin,
    pub(crate) dest: PathBuf,
    /// 解压条目；`dest` 是目标目录本身。
    pub(crate) archive: bool,
    pub(crate) exec: bool,
}

/// 一个资产的绝对来源：远程 URL，或本机文件。
///
/// 绝对 URL 的 `src` 永远走到 [`Origin::Url`]；绝对本地路径与相对 `src`
/// （拼上文档目录后）走到 [`Origin::File`]。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    Url(String),
    File(PathBuf),
}

impl Origin {
    /// 展示与清单共用的字面量。本地路径统一 `/` 分隔，Windows 也一样。
    pub(crate) fn as_str(&self) -> String {
        match self {
            Self::Url(url) => url.clone(),
            Self::File(path) => path_to_slash(path),
        }
    }

    /// 来源是本机文件吗。这类条目走 `fs::copy`，不碰网络——汇总行据此
    /// 注明其中几条来自本地。
    pub(crate) fn is_local(&self) -> bool {
        matches!(self, Self::File(_))
    }
}
