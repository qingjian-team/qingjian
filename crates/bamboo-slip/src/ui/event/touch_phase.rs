//! 触点阶段：按下、移动、抬起、系统取消。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TouchPhase {
    Down,

    Move,

    Up,

    Cancel,
}
