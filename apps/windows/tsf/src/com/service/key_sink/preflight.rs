//! 组句外的数字、标点和上屏后的直通键：在 `OnTestKeyDown` 里先问 Server，不转换的真正还给应用。
//!
//! 还给应用而不是替它插入，是因为有的输入框只认按键：
//! - 未设 `KEYBOARD_DISABLED` 的 `IS_NUMERIC_PASSWORD`（绿联等）里 `InsertTextAtSelection` 光标不前进，数字会倒序；
//! - Tk 把输入法上屏字符的编码当虚拟键码用：`.` 是 `VK_DELETE`、`-` 是 `VK_INSERT`、`'` 是 `VK_RIGHT`。

use qingjian_platform::protocol::{CaretEdit, KeyEvent};
use windows::Win32::Foundation::LPARAM;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_DELETE, VK_TAB};
use windows::Win32::UI::TextServices::ITfContext;
use windows::Win32::UI::WindowsAndMessaging::GetMessageTime;
use windows::core::Ref;

use super::should_preflight_passthrough;
use crate::com::key::event::is_nav;
use crate::com::log::log;
use crate::com::service::TextService_Impl;
use crate::com::service::next::Next;

impl TextService_Impl {
    /// 来了另一条按键消息：上一个键只测不按、没人取走的结果作废，免得套到这个键上。
    pub(super) fn drop_unclaimed_preflight(&self, vk: u32, lparam: LPARAM) {
        if self.last_passthrough_key.get() != Some(message_stamp(vk, lparam)) {
            self.pending_preflight.borrow_mut().take();
        }
    }

    /// 组句外紧随上屏的空格 / 回车 / 退格 / Shift 大写：在 Test 阶段先通知 Server 同步上文，
    /// Server 回纯 Passthrough 时不吃键，应用仍收原生按键（不破坏 WinForms / 记事本 / 终端手感）；
    /// Server 若因自动空格补出了 `" C"`，缓存结果并在 `OnKeyDown` 写入。
    pub(super) fn preflight_passthrough(
        &self,
        pic: &Ref<ITfContext>,
        event: KeyEvent,
        lparam: LPARAM,
    ) -> Option<bool> {
        if self.shared.composing()
            || self.shared.translating()
            || !self.shared.has_recent_commits()
            || self.would_eat(&event)
            || !(should_preflight_passthrough(&event)
                || self.shared.after_digit() && moves_caret(&event))
        {
            return None;
        }
        if event.virtual_key == VK_BACK.0 as u32 && self.shared.take_injected_backspace() {
            return Some(false);
        }
        let stamp = message_stamp(event.virtual_key, lparam);
        if self.last_passthrough_key.get() == Some(stamp) {
            return Some(false);
        }
        self.pending_preflight.borrow_mut().take();
        if !self.ensure_connected() {
            return Some(false);
        }
        let Some(next) = self.query_key(pic, event) else {
            return Some(false);
        };
        self.last_passthrough_key.set(Some(stamp));
        if event.virtual_key == VK_BACK.0 as u32 {
            self.shared.note_passthrough_backspace();
        } else {
            self.shared.clear_recent_commits();
        }
        if let Next::Document {
            consumed: false,
            commit: None,
            preedit,
            caret: Some(CaretEdit::DeletePair { opener, closer }),
        } = &next
            && preedit.is_empty()
        {
            self.shared.set_emptied_backspace(false);
            self.handle_pair_backspace(pic, *opener, *closer);
            return Some(false);
        }
        if passthrough_native(&next) {
            self.shared.set_emptied_backspace(false);
            return Some(false);
        }
        *self.pending_preflight.borrow_mut() = Some(next);
        Some(true)
    }

    /// 没在组句的数字 / 标点：在 Test 里先问 Server。
    ///
    /// - Passthrough（且无待上屏 / 组句）：返回 `Some(false)`——不吃，键原生进应用；
    /// - Consumed（注音音节键、转全角的标点、问字前缀等）：缓存结果并返回 `Some(true)`，`OnKeyDown` 再应用；
    /// - 不是这类键：返回 `None`，走普通 `would_eat`。
    pub(super) fn preflight_direct(
        &self,
        pic: &Ref<ITfContext>,
        event: KeyEvent,
        lparam: LPARAM,
    ) -> Option<bool> {
        if self.shared.composing() || self.shared.translating() || !is_direct_key(&event) {
            return None;
        }
        // 同一条消息可能来两次 Test：再问一遍会让成对引号翻两次
        let stamp = message_stamp(event.virtual_key, lparam);
        if self.last_passthrough_key.get() == Some(stamp) {
            return Some(self.pending_preflight.borrow().is_some());
        }
        self.pending_preflight.borrow_mut().take();
        if !self.ensure_connected() {
            // 与 eats_without_server 一致：断连时数字 / 标点原样交给应用
            return Some(false);
        }
        let Some(next) = self.query_key(pic, event) else {
            return Some(false);
        };
        self.last_passthrough_key.set(Some(stamp));
        if passthrough_native(&next) {
            log("digit or punctuation passthrough: releasing key to app in OnTestKeyDown");
            // 应用自己插入的字也算刚上屏：紧接着的空格、退格、方向键才会报给 Server，数字后的 `.` 靠它判断
            if let Some(c) = event.character {
                self.shared.note_committed(c.encode_utf8(&mut [0; 4]));
            }
            return Some(false);
        }
        *self.pending_preflight.borrow_mut() = Some(next);
        Some(true)
    }
}

/// 一条按键消息的指纹：同一条消息的多次 `OnTestKeyDown` 相同，换一条就不同。
pub(super) fn message_stamp(vk: u32, lparam: LPARAM) -> (u32, isize, i32) {
    (vk, lparam.0, unsafe { GetMessageTime() })
}

/// 会不会直接变成一个字符进应用的数字 / 半角标点（带 Ctrl / Alt / Win 的归快捷键，不算）。
pub(super) fn is_direct_key(event: &KeyEvent) -> bool {
    !event.modifiers.has_command_key()
        && event
            .character
            .is_some_and(|c| c.is_ascii_digit() || c.is_ascii_punctuation())
}

/// 会把光标挪离数字的键（方向键、翻页、Home / End、Tab、Delete）。只在刚打完数字时报给 Server：
/// 补成对符号时本输入法自己会模拟方向键，那时前面是符号，不会报。
pub(super) fn moves_caret(event: &KeyEvent) -> bool {
    !event.modifiers.has_command_key()
        && (is_nav(event.virtual_key)
            || event.virtual_key == u32::from(VK_TAB.0)
            || event.virtual_key == u32::from(VK_DELETE.0))
}

/// Server 回的结果能否在 Test 阶段直接放行（不吃、不 InsertText）。
pub(super) fn passthrough_native(next: &Next) -> bool {
    matches!(
        next,
        Next::Document {
            consumed: false,
            commit,
            preedit,
            caret: None,
        } if preedit.is_empty() && commit.as_ref().is_none_or(|text| text.is_empty())
    ) || matches!(next, Next::Abort)
}
