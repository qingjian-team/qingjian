//! 用户导入的一本形码词库。

use std::path::PathBuf;

/// 用户导入的一本形码词库。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeWords {
    /// 文件名（不含扩展名），`[dictionaries] disabled` 按它开关。
    pub stem: String,

    /// 词库文件路径。
    pub path: PathBuf,

    /// 给哪套方案的。
    pub scheme: String,
}
