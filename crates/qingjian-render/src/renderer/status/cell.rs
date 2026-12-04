//! 状态条的一格。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusCell {
    /// 一段文字；`emphasized` 用品牌色（当前模式、生效中的全角标点），否则用译文的灰。
    Text { text: String, emphasized: bool },

    /// 符号面板那一格：文字当兜底，主题可以用 `panel` 条件把它单独画成图标。
    Panel { text: String },

    /// 打开设置的齿轮。
    Gear,
}

impl StatusCell {
    pub fn text(text: impl Into<String>, emphasized: bool) -> Self {
        Self::Text {
            text: text.into(),
            emphasized,
        }
    }

    pub fn panel(text: impl Into<String>) -> Self {
        Self::Panel { text: text.into() }
    }
}
