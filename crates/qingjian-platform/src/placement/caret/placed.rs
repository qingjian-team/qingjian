//! 贴光标行摆好的窗口。

use crate::placement::Rect;

/// 摆好的窗口。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretPlacement {
    pub rect: Rect,

    /// 整块都在光标行上方：竖排候选据此倒着排。
    pub above: bool,
}
