//! 状态条的一格。

use super::StatusMode;
use crate::theme::file::StatusLabels;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusCell {
    /// 一段文字；`emphasized` 用品牌色（当前模式、生效中的全角标点），否则用译文的灰。
    Text {
        text: String,

        emphasized: bool,

        /// 模式格当前表示哪种输入状态，主题按它换字；别的格为 `None`。
        mode: Option<StatusMode>,

        /// 宽度至少够放其中最宽的一段，见 [`StatusCell::sized_for`]。
        sized_for: Vec<String>,
    },

    /// 打开设置的齿轮。
    Gear,
}

impl StatusCell {
    pub fn text(text: impl Into<String>, emphasized: bool) -> Self {
        Self::Text {
            text: text.into(),
            emphasized,
            mode: None,
            sized_for: Vec::new(),
        }
    }

    /// 宽度按 `widest`（这一格会显示的最宽的文字）留出，内容居中：格子换文字时状态条的长度不变。
    pub fn sized_for(mut self, widest: impl Into<String>) -> Self {
        if let Self::Text { sized_for, .. } = &mut self {
            sized_for.push(widest.into());
        }
        self
    }

    /// 这是模式格，`text` 是 `status` 状态的缺省字；主题写了 `status_bar.labels` 时换成主题的。
    pub fn for_mode(mut self, status: StatusMode) -> Self {
        if let Self::Text { mode, .. } = &mut self {
            *mode = Some(status);
        }
        self
    }

    /// 换上主题给模式格写的字，宽度按写了的几个字里最宽的留；还有状态没写时也够放缺省字（缺省的几个字一样宽）。
    pub(super) fn labelled(&self, labels: &StatusLabels) -> Self {
        let Self::Text {
            text,
            emphasized,
            mode: Some(mode),
            ..
        } = self
        else {
            return self.clone();
        };
        let mut widest: Vec<String> = labels.written().map(str::to_owned).collect();
        if !widest.is_empty() && widest.len() < StatusLabels::COUNT {
            widest.push(text.clone());
        }
        Self::Text {
            text: labels.get(*mode).unwrap_or(text).to_owned(),
            emphasized: *emphasized,
            mode: Some(*mode),
            sized_for: widest,
        }
    }
}
