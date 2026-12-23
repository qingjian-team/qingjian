//! 上下文禁了键盘（密码框、空上下文，见 [`context`](crate::com::context)）：整键放行、不组句。

use windows::Win32::UI::TextServices::ITfContext;
use windows::core::Ref;

use crate::com::context::keyboard_disabled_by;
use crate::com::log::log;
use crate::com::service::TextService_Impl;

impl TextService_Impl {
    /// 始终检查上下文有没有禁键盘：禁了整键放行、不组句，按键不记日志。
    /// 若组句态尚未清零时切入了密码框，立即清理本地组句状态并放行，避免按键被拦截或进入日志。
    pub(super) fn keyboard_disabled(&self, pic: &Ref<ITfContext>) -> bool {
        let Ok(context) = pic.ok() else {
            return false;
        };
        let reason = keyboard_disabled_by(context);
        self.log_keyboard_disabled(reason);
        if reason.is_some() {
            if self.shared.composing() {
                self.shared.end_composing();
            }
            self.shared.set_private(true);
        }
        reason.is_some()
    }

    /// 只在变化时记一行：每个键都记会让人数出密码有几位。
    fn log_keyboard_disabled(&self, reason: Option<&'static str>) {
        if self.keyboard_disabled_reason.replace(reason) == reason {
            return;
        }
        match reason {
            Some(reason) => log(&format!(
                "keyboard disabled by the context ({reason}): keys pass through"
            )),
            None => log("keyboard enabled again by the context"),
        }
    }
}
