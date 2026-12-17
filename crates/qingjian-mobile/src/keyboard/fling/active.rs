//! 正在进行的惯性滚动。

use crate::keyboard::fling::target::FlingTarget;

/// 松手后的惯性衰减滚动态（每 ~16ms 随 `on_tick` 步进并自然衰减）。
#[derive(Debug, Clone, Copy)]
pub(in crate::keyboard) struct ActiveFling {
    pub(in crate::keyboard) target: FlingTarget,
    pub(in crate::keyboard) velocity_px_s: f32,
    pub(in crate::keyboard) last_ms: u64,
}
