//! 面向 iOS / 外部 C 调用方的导出函数。所有函数均须在主线程（或外部串行队列）上成对访问同一句柄。

pub(super) mod chat;
pub(super) mod cloud;
pub(super) mod config;
pub(super) mod delete;
pub(super) mod frame;
pub(super) mod input;
pub(super) mod lifecycle;
pub(super) mod overlays;
pub(super) mod panel;
pub(super) mod top_bar;
pub(super) mod voice;

use crate::gesture::TouchOutcome;

use crate::ffi::handle::QjMobileHandle;
use crate::ffi::types::{QJ_HAPTIC_HOLD, QJ_HAPTIC_TAP, QjTouchResult};

fn enqueue_outcome(handle: &mut QjMobileHandle, outcome: TouchOutcome) -> QjTouchResult {
    handle.pending_commands.extend(outcome.commands);
    let mut haptic = 0u8;
    if outcome.haptic {
        haptic |= QJ_HAPTIC_TAP;
    }
    if outcome.haptic_hold {
        haptic |= QJ_HAPTIC_HOLD;
    }
    QjTouchResult {
        haptic,
        needs_render: u8::from(outcome.needs_render),
        command_count: handle.pending_commands.len().min(u32::MAX as usize) as u32,
        next_tick_ms: outcome.next_tick_ms.unwrap_or(0),
    }
}
