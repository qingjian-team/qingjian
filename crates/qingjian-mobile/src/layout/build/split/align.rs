//! 分体键盘单侧半区的水平对齐方式。

/// 分体单侧半区内键列的水平对齐方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::layout) enum HalfAlign {
    /// 贴半区左缘起排。
    Start,

    /// 在半区内水平居中。
    Center,

    /// 贴半区右缘对齐。
    End,
}
