//! 一次面板触摸累计的反馈。

use crate::gesture::TouchOutcome;
use crate::session::ShellCommand;

/// 一次面板触摸各阶段累计的反馈，最后拼成 [`TouchOutcome`]。
#[derive(Default)]
pub(in crate::keyboard) struct PanelFeedback {
    pub(in crate::keyboard) commands: Vec<ShellCommand>,

    pub(in crate::keyboard) haptic: bool,

    pub(in crate::keyboard) needs_render: bool,
}

impl PanelFeedback {
    pub(in crate::keyboard) fn into_outcome(self, next_tick_ms: Option<u64>) -> TouchOutcome {
        TouchOutcome {
            haptic: self.haptic,
            haptic_hold: false,
            needs_render: self.needs_render,
            commands: self.commands,
            next_tick_ms,
        }
    }
}
