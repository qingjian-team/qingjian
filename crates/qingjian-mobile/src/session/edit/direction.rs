//! 文本编辑板光标移动方向。

/// 文本编辑板光标移动方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CursorDirection {
    /// 上移一行。
    Up,

    /// 下移一行。
    Down,

    /// 左移一格。
    Left,

    /// 右移一格。
    Right,

    /// 移到开头。
    Start,

    /// 移到结尾。
    End,
}

impl CursorDirection {
    /// 转成稳定的紧凑编码（供 C ABI 与 JNI 传输）。
    pub const fn as_raw(self) -> u8 {
        match self {
            Self::Up => 0,
            Self::Down => 1,
            Self::Left => 2,
            Self::Right => 3,
            Self::Start => 4,
            Self::End => 5,
        }
    }
}
