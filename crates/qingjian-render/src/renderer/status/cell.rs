//! 状态条的一格。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusCell {
    /// 一段文字；`emphasized` 用品牌色（当前模式、生效中的全角标点），否则用译文的灰。
    Text {
        text: String,

        emphasized: bool,

        /// 宽度至少够放这段文字，见 [`StatusCell::sized_for`]。
        sized_for: Option<String>,
    },

    /// 打开设置的齿轮。
    Gear,
}

impl StatusCell {
    pub fn text(text: impl Into<String>, emphasized: bool) -> Self {
        Self::Text {
            text: text.into(),
            emphasized,
            sized_for: None,
        }
    }

    /// 宽度按 `widest`（这一格会显示的最宽的文字）留出，内容居中：格子换文字时状态条的长度不变。
    pub fn sized_for(mut self, widest: impl Into<String>) -> Self {
        if let Self::Text { sized_for, .. } = &mut self {
            *sized_for = Some(widest.into());
        }
        self
    }
}
