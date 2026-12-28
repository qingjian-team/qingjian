//! 拆开音节的候选与敲入拼音的接近程度。

/// 拆开音节读出的候选与敲入拼音的接近程度，供 [`super::arrange`] 区分手误兜底与无关拆读。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitProximity {
    /// 读音远离敲入拼音。
    Far,
    /// 与敲入拼音等长开头相差不超过一次编辑（`nihao` → `ni he` 你喝）。
    NearPrefix,
    /// 满足 [`Self::NearPrefix`] 且完整读音与整段敲入拼音也相差不超过一次编辑（`wodei` → `wo de` 我的）。
    NearWhole,
}
