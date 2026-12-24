//! 笔画输入的单字命中。

/// 按笔顺找到的一个字。
#[derive(Clone, Copy, Debug)]
pub(crate) struct StrokeHit {
    pub ch: char,

    /// 最常见读音（给单字候选挂音节用）。
    pub reading: &'static str,

    /// 全部读音（空格分隔，给多字词组按读音反查词库用）。
    pub all_readings: &'static str,

    /// 整字笔顺长度与输入完全一致。
    pub exact: bool,

    /// 来自容错编辑距离（精确与前缀皆无命中时兜底）。
    pub fuzzy: bool,

    /// 拆字表里的字频序号（越小越常用）。
    pub rank: u32,
}
