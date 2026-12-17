//! 候选条释义小字分段颜色语义（对齐 `apps/android/core/src/strip/mod.rs`）。

/// 候选条释义小字分段颜色语义（对齐 `apps/android/core/src/strip/mod.rs`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlossTone {
    /// 词性缩写（`n.` / `v.`）。
    Pos,
    /// 普通释义正文。
    Gloss,
    /// 生词高亮释义正文。
    Fresh,
    /// 淡色振假名注释（`(かいはつ)`）。
    Faint,
}
