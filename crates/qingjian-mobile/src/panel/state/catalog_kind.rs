//! 符号 / 表情目录面板的顶层分组。

use qingjian_core::PanelGroup;

/// 符号 / 表情目录面板的顶层分组。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogKind {
    /// 标点、数学、箭头等符号分类。
    Symbols,

    /// Unicode Emoji 表情分类（Android COLRv1 / iOS CoreText Apple Color Emoji）。
    Emoji,
}

impl CatalogKind {
    /// 转成 Core 的 [`PanelGroup`]。
    pub fn to_panel_group(self) -> PanelGroup {
        match self {
            Self::Symbols => PanelGroup::Symbols,
            Self::Emoji => PanelGroup::Emoji,
        }
    }
}
