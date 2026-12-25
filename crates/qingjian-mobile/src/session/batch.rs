//! 展开候选网格的分批位置。

/// 当前是第几批、一共几批。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateBatch {
    /// 当前批，从 0 起。
    pub index: usize,

    /// 总批数，至少 2（只有一批时不分批）。
    pub total: usize,
}

impl CandidateBatch {
    /// 前面还有一批。
    pub fn has_previous(&self) -> bool {
        self.index > 0
    }

    /// 后面还有一批。
    pub fn has_next(&self) -> bool {
        self.index + 1 < self.total
    }

    /// 给用户看的「第几批 / 共几批」。
    pub fn label(&self) -> String {
        format!("{} / {}", self.index + 1, self.total)
    }
}
