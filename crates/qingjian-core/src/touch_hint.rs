//! 触屏落点提示。

/// 按下的点靠近两键交界时，另一边是哪个键、把敲的换成它要多大代价。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchHint {
    /// 交界另一边的键：全拼与双拼是小写字母，九宫格是 `'2'..='9'`。
    pub alt: char,

    /// 换成 `alt` 的代价（nat），越靠近交界线越低。
    pub cost: f64,
}
