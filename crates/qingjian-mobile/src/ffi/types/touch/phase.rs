//! C ABI 触摸阶段，与 [`TouchPhase`] 一一对应。

use bamboo_slip::TouchPhase;

/// 一次触摸事件所处的阶段。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QjTouchPhase {
    /// 手指按下。
    Down = 0,

    /// 手指移动。
    Move = 1,

    /// 手指抬起。
    Up = 2,

    /// 系统中断取消。
    Cancel = 3,
}

impl QjTouchPhase {
    /// 安全解析外部 C 传入的原始字节，非法值返回 `None`（防止跨 FFI 枚举 UB）。
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Down),
            1 => Some(Self::Move),
            2 => Some(Self::Up),
            3 => Some(Self::Cancel),
            _ => None,
        }
    }
}

impl From<QjTouchPhase> for TouchPhase {
    fn from(value: QjTouchPhase) -> Self {
        match value {
            QjTouchPhase::Down => Self::Down,
            QjTouchPhase::Move => Self::Move,
            QjTouchPhase::Up => Self::Up,
            QjTouchPhase::Cancel => Self::Cancel,
        }
    }
}
