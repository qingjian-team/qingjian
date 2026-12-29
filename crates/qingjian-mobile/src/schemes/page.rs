//! 方案管理接口返回给宿主 App 的完整页面快照。

use serde::Serialize;

use super::SchemeItem;

/// 双拼与形码方案列表以及操作结果提示。
#[derive(Debug, Clone, Serialize)]
pub struct SchemePage {
    /// 所有可选双拼方案（内置在前，自定义在后）。
    pub shuangpin: Vec<SchemeItem>,

    /// 所有可选形码方案（内置五笔在前，自定义在后）。
    pub code: Vec<SchemeItem>,

    /// 导入或删除后的结果文案；纯查询时为空。
    pub message: String,

    /// 导入成功时的方案 id。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported_id: Option<String>,

    /// 导入成功时的方案种类（`"shuangpin"` 或 `"code"`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported_kind: Option<String>,
}
