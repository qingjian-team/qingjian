//! 导入成功后的方案摘要。

use serde::Serialize;

use super::SchemeKind;

/// 导入成功的结果，供设置界面回显名称、id 与词条数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedScheme {
    /// 落盘后的方案目录名与配置 id。
    pub id: String,

    /// 界面展示的方案名称。
    pub label: String,

    /// 方案种类（双拼或形码）。
    pub kind: SchemeKind,

    /// 码表词条数；双拼方案为 `0`。
    pub entries: usize,
}
