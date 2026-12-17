//! 惯性滚动作用在哪一块。

/// 惯性滑动目标区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::keyboard) enum FlingTarget {
    CandidateStrip,
    Toolbar,
    PanelVertical,
    CatalogTabs,
    PhraseGroups,
    SideColumn,
}
