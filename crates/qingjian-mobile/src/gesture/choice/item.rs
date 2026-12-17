//! 选择气泡内的单个选项。

use serde::Serialize;

/// 选择气泡内的单个选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChoiceItem {
    /// 主标题（字母、数字、符号、语言名、译文或「删除」）。
    pub title: String,

    /// 可选底部说明（如译文词性缩写 `n.` / `v.`）。
    pub note: String,

    /// 是否生词强调色。
    pub fresh: bool,
}

impl ChoiceItem {
    /// 构造仅含主标题的选项。
    pub fn simple(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            note: String::new(),
            fresh: false,
        }
    }
}
