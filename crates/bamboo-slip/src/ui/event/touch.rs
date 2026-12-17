//! 多点触控事件：按系统分配的触点标识（Android pointerId / iOS UITouch 标识）区分同时按下的多根手指。

use super::TouchPhase;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchEvent {
    /// 触点唯一标识，从 `Down` 到 `Up` / `Cancel` 期间保持不变。
    pub id: u64,

    /// 当前阶段。
    pub phase: TouchPhase,

    /// 横坐标（像素，原点在画布左上角）。
    pub x: f32,

    /// 纵坐标（像素，原点在画布左上角）。
    pub y: f32,

    /// 宿主单调时间戳（毫秒），供长按、连击与滑动速度判断用。
    pub time_ms: u64,
}
