//! 分体键盘单侧半区的水平对齐方式。

/// 分体单侧半区内键列的水平对齐方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::layout) enum HalfAlign {
    /// 贴半区左缘起排。
    Start,

    /// 向中缝方向错位缩进（用于 9 键第二排，避免 A / L 贴近屏幕最外缘）。
    Inward,
}
