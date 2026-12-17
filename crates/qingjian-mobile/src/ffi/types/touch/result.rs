//! C ABI 触摸结果：这次触摸要不要震动、要不要重画、排了几条命令。

/// 一次触摸事件的处理结果。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct QjTouchResult {
    /// 触觉反馈位标志（`0` 无，`QJ_HAPTIC_TAP` 轻敲，`QJ_HAPTIC_HOLD` 长按/弹窗；非 0 兼容旧判断）。
    pub haptic: u8,

    /// 非 0 表示画面有更新，应调用 `qj_mobile_render`。
    pub needs_render: u8,

    /// 本次新增后队列里待消费的命令总数。
    pub command_count: u32,

    /// 下次调用 `qj_mobile_tick` 的等待毫秒数；0 表示无需定时唤醒。
    pub next_tick_ms: u64,
}
