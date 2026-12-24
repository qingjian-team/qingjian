//! 窗口与光标行的间隙。

/// 窗口与光标行之间留多少。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretGaps {
    /// 窗口在光标行下方时。
    pub below: f64,

    /// 窗口在光标行上方时。
    pub above: f64,
}
