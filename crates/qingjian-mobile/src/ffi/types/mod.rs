//! C ABI 透明值类型（全部 `#[repr(C)]`，高频触摸与渲染路径零 JSON 序列化）。

mod command;
mod dirty_rect;
mod frame_view;
mod metrics;
mod touch;

pub use command::QjCommand;
pub use command::QjCommandKind;
pub use dirty_rect::QjDirtyRect;
pub use frame_view::QjFrameView;
pub use metrics::QjMetrics;
pub use touch::QjTouchPhase;
pub use touch::QjTouchResult;

/// `QjTouchResult::haptic` 位标志：无触觉反馈。
pub const QJ_HAPTIC_NONE: u8 = 0;

/// `QjTouchResult::haptic` 位标志：轻敲按键反馈（bit 0）。
pub const QJ_HAPTIC_TAP: u8 = 1 << 0;

/// `QjTouchResult::haptic` 位标志：长按弹窗 / 空格进光标 / 连选触发反馈（bit 1）。
pub const QJ_HAPTIC_HOLD: u8 = 1 << 1;
