//! `ITfKeyEventSink`：所有键先经 `OnTestKeyDown` 判吃不吃（[`TextService_Impl::would_eat`]，与 Router 的分派对齐），
//! 吃的键在 `OnKeyDown` 里转发给 Server 并按结果更新文档；单击中英切换键（`[shortcut] switch_mode`）的判定与保留键命中也在这里。
//! 上下文禁了键盘（密码框，见 [`context`](crate::com::context)）时没在组句的键一律放行。
//! 没在组句的数字在 Test 里先问 Server：Passthrough 不吃（原生投递），避免 `InsertTextAtSelection`
//! 在未设 `KEYBOARD_DISABLED` 的 `IS_NUMERIC_PASSWORD`（绿联等）里光标不前进导致倒序。

use std::time::Instant;

use windows::Win32::Foundation::{FALSE, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_CAPITAL, VK_ESCAPE, VK_LSHIFT, VK_RSHIFT, VK_SHIFT,
};
use windows::Win32::UI::TextServices::{ITfContext, ITfKeyEventSink_Impl};
use windows::core::{BOOL, GUID, Ref, Result};

use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::{KeyEvent, KeyOutcome};

use super::TextService_Impl;
use super::next::Next;
use crate::client::KeyReply;
use crate::com::composition::preedit_string;
use crate::com::key::event::{
    digit_key, is_edit, is_letter, is_mode_letter, is_nav, to_key_event_with_modes,
};
use crate::com::key::preserved;
use crate::com::log::{key_label, log};

impl ITfKeyEventSink_Impl for TextService_Impl {
    /// 失焦：把敲了一半的拼音原样落定（对应 macOS 的 `commitComposition`）。切窗口时这条回调不触发，
    /// 靠的是 [`crate::com::focus`]；两条路都汇到 [`TextService_Impl::set_focus`]，落定只有一份。
    fn OnSetFocus(&self, fforeground: BOOL) -> Result<()> {
        self.set_focus(fforeground.as_bool());
        Ok(())
    }

    /// 所有键（含之后被吃掉的）都先经过这里，Shift 单击的判定放在这一层。
    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let vk = wparam.0 as u32;
        self.note_key_down(vk, lparam);
        if self.shared.has_pending_association() {
            self.shared.cancel_association();
            self.shared.hide_candidates();
        }
        if self.keyboard_disabled(&pic) {
            if self.shared.following_up() {
                self.shared.end_composing();
            }
            return Ok(FALSE);
        }
        if self.shared.following_up() && self.shared.last_context().as_ref() != pic.ok().ok() {
            self.shared.end_composing();
        }
        let event = self.key_event(vk, is_repeat(lparam));
        if let Some(eat) = self.preflight_digit(&pic, event) {
            return Ok(eat.into());
        }
        let eat = self.would_eat(&event);
        // 不吃的键交给应用：用户的动作已经离开这段组句了，
        // 「刚删空」到此作废（issue #932）。不清的话它会一直留着，
        // 下一轮在组句外长按退格时第一记被吃、系统的自动重复被截断，
        // 表现为「只删一个就不动了」。
        if !eat {
            if self.shared.following_up() {
                self.shared.end_composing();
            }
            self.shared.set_emptied_backspace(false);
        }
        Ok(eat.into())
    }

    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        let vk = wparam.0 as u32;
        self.note_key_down(vk, lparam);
        if self.keyboard_disabled(&pic) {
            return Ok(FALSE);
        }
        let event = self.key_event(vk, is_repeat(lparam));
        if let Some(next) = self.pending_digit.borrow_mut().take() {
            return Ok(self.apply_key_outcome(pic, &event, next).into());
        }
        Ok(self.handle_key(pic, event).into())
    }

    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.note_key_up(wparam.0 as u32);
        Ok(FALSE)
    }

    fn OnKeyUp(&self, _pic: Ref<ITfContext>, wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        self.note_key_up(wparam.0 as u32);
        Ok(FALSE)
    }

    /// 保留键命中：切中英由 DLL 处理，翻译和组句中的 AI 联想转发给 Server。
    fn OnPreservedKey(&self, pic: Ref<ITfContext>, rguid: *const GUID) -> Result<BOOL> {
        let guid = unsafe { *rguid };
        log(&format!("保留键命中 guid={guid:?}"));
        if self.keyboard_disabled(&pic) {
            return Ok(FALSE);
        }
        self.key_tap.cancel();
        if guid == preserved::GUID_PUNCTUATION {
            return Ok(
                (self.punctuation_combo.get().is_some() && self.toggle_punctuation()).into(),
            );
        }
        if guid == preserved::GUID_SWITCH_MODE {
            self.set_english_mode(!self.mode_state.english());
            return Ok(true.into());
        }
        let combo = if guid == preserved::GUID_TRANSLATE {
            self.translate_combo.get()
        } else if guid == preserved::GUID_TRANSLATE_PANEL && !self.shared.composing() {
            self.translate_panel_combo.get()
        } else if guid == preserved::GUID_PREDICT && self.shared.composing() {
            self.predict_combo.get()
        } else if guid == preserved::GUID_PRONOUNCE && self.shared.composing() {
            // 不在组句时返回 FALSE，把组合照常交还应用；Server 还会再判有没有高亮候选。
            self.pronounce_combo.get()
        } else if guid == preserved::GUID_TRADITIONAL {
            self.traditional_combo.get()
        } else {
            None
        };
        let Some(combo) = combo else {
            return Ok(FALSE);
        };
        let event = preserved::key_event(combo, self.mode_state.english());
        Ok(self.forward_key(pic, event).into())
    }
}

impl TextService_Impl {
    /// 没有实际组句时检查应用禁键盘的状态，包括只显示上屏后联想时。
    /// 真正组句中由应用先终止组句。每键两次 compartment 读取，微秒级。
    fn keyboard_disabled(&self, pic: &Ref<ITfContext>) -> bool {
        if self.shared.composing() && !self.shared.following_up() {
            return false;
        }
        let Ok(context) = pic.ok() else {
            return false;
        };
        let disabled = crate::com::context::keyboard_disabled(context);
        if disabled {
            log("keyboard disabled by input context; passing the key through");
        }
        disabled
    }

    /// `repeat` 是这一记是不是按住不放的自动重复（`lParam` bit 30）。退格用它区分
    /// 「手一直按着」与「手一下一下点」，见 issue #932。
    fn key_event(&self, vk: u32, repeat: bool) -> KeyEvent {
        to_key_event_with_modes(vk, self.mode_state.english(), self.mode_state.vietnamese())
            .with_repeat(repeat)
    }

    fn note_key_down(&self, vk: u32, lparam: LPARAM) {
        let shift = is_shift(vk);
        // 给 Chromium 系应用挪光标时模拟的 Shift（见 `key::inject`）不是用户按的
        if shift && self.shared.take_injected_shift() {
            return;
        }
        if !shift && self.key_tap.take_pending_shift() && self.mode_state.switch_keys().shift {
            self.commit_pending();
            self.mode_state.switch_chinese_foreign();
            self.refresh_mode_indicator();
            self.report_mode();
        }
        self.key_tap
            .key_down(vk, lparam, self.mode_state.tap_keys());
    }

    fn note_key_up(&self, vk: u32) {
        if vk == u32::from(VK_CAPITAL.0) {
            self.mode_state.notify();
        }
        if is_shift(vk) && self.shared.take_injected_shift() {
            return;
        }
        if self.key_tap.key_up(vk, self.mode_state.tap_keys()) {
            if is_shift(vk) {
                if !self.mode_state.third_enabled() {
                    if self.mode_state.switch_keys().shift {
                        self.set_english_mode(!self.mode_state.english());
                    }
                } else if self.key_tap.double_shift(true) {
                    self.commit_pending();
                    self.mode_state.switch_foreign();
                    self.refresh_mode_indicator();
                    self.report_mode();
                }
            } else if self.mode_state.third_enabled() {
                self.commit_pending();
                self.mode_state.switch_chinese_foreign();
                self.refresh_mode_indicator();
                self.report_mode();
            } else {
                self.set_english_mode(!self.mode_state.english());
            }
        }
    }

    /// 轮询取走超过 400 ms、没有第二下的 Shift；只有配置勾了单击 Shift 才切模式。
    pub(super) fn resolve_pending_shift(&self) {
        if !self.key_tap.resolve_shift() {
            return;
        }
        if !self.mode_state.switch_keys().shift {
            return;
        }
        self.commit_pending();
        self.mode_state.switch_chinese_foreign();
        self.refresh_mode_indicator();
        self.report_mode();
    }

    /// 这个键吃不吃，与 Router 的分派对齐；`OnTestKeyDown` 用，无副作用。判定见 [`eats_key`]。
    ///
    /// 带 Ctrl/Alt/Win 只有组句中的「修饰键 + 数字」送 Server（译词 / 删候选）、组句中的 AI / 单字 / 按词跳组合键、
    /// 面板翻译框里的 Ctrl+A 送 Server（全选）、组句中的发音快捷键（`[shortcut] pronounce`）送 Server，
    /// 其余归应用（翻译选中文字走保留键）；
    /// 字母只有「中文模式、没在组句、按住 Shift 的大写」归应用（`[general] shift_letter = "compose"` 时也吃，
    /// 让它起一段组句），其中 V / U / I 仍送 Server：双拼下是表达式 / 问字入口；
    /// 组句中功能键 / 方向键 / 可打印字符都吃；没在组句时数字 / 标点也先「测吃」送去转全角（中英各有一份开关），
    /// Server 不转的回 Passthrough 再放行；`?` 是问字前缀。
    /// 没在组句的数字另走 [`Self::preflight_digit`]：Passthrough 时 Test 就不吃。
    fn would_eat(&self, event: &KeyEvent) -> bool {
        if self.shared.text_box() && is_select_all(event) {
            return true;
        }
        let input = self.input_settings.get().unwrap_or_default();
        if self.shared.following_up() {
            return event.virtual_key == u32::from(VK_ESCAPE.0)
                || (input.wubi_association && matches!(event.virtual_key, 0x21 | 0x22))
                || input.accepts_wubi_follow_up_space(event)
                || eats_key(
                    event,
                    false,
                    false,
                    input.shift_letter_compose,
                    input.english_candidates,
                );
        }
        eats_key(
            event,
            self.shared.composing(),
            self.shared.translating(),
            input.shift_letter_compose,
            input.english_candidates,
        ) || pronounce_key(event, self.shared.composing(), input.pronounce)
            || guard_backspace(event, self.shared.emptied_backspace())
            || (self.shared.composing()
                && [input.predict, input.single_chars, input.next_word]
                    .into_iter()
                    .flatten()
                    .any(|combo| combo.matches(event)))
    }

    /// 没在组句的数字：在 Test 里先问 Server。
    ///
    /// - Passthrough（且无待上屏 / 组句）：返回 `Some(false)`——不吃，键原生进应用（绿联
    ///   `IS_NUMERIC_PASSWORD` 等未设 `KEYBOARD_DISABLED` 的框里，`InsertTextAtSelection` 光标不跟会倒序）；
    /// - Consumed（注音音节键等）：缓存结果并返回 `Some(true)`，`OnKeyDown` 再应用；
    /// - 不是这类键：返回 `None`，走普通 `would_eat`。
    fn preflight_digit(&self, pic: &Ref<ITfContext>, event: KeyEvent) -> Option<bool> {
        if self.shared.composing() || self.shared.translating() {
            return None;
        }
        if event.modifiers.has_command_key() {
            return None;
        }
        if !event.character.is_some_and(|c| c.is_ascii_digit()) {
            return None;
        }
        self.pending_digit.borrow_mut().take();
        if !self.ensure_connected() {
            // 与 eats_without_server 一致：断连时数字原样交给应用
            return Some(false);
        }
        let Some(next) = self.query_key(pic, event) else {
            return Some(false);
        };
        if digit_passthrough_native(&next) {
            log("数字 Passthrough，Test 放行给应用（不经 InsertTextAtSelection）");
            return Some(false);
        }
        *self.pending_digit.borrow_mut() = Some(next);
        Some(true)
    }

    /// 不吃的键绝不碰组句（否则光标一移，组句会把拼音重插到别处）。
    fn handle_key(&self, pic: Ref<ITfContext>, event: KeyEvent) -> bool {
        if !self.would_eat(&event) {
            // 不吃：交给应用，同 `OnTestKeyDown` 那条路一样把「刚删空」作废
            self.shared.set_emptied_backspace(false);
            return false;
        }
        self.forward_key(pic, event)
    }

    /// 把按键送给 Server 并按结果更新文档；返回吃不吃。
    fn forward_key(&self, pic: Ref<ITfContext>, event: KeyEvent) -> bool {
        // 没连上 Server（没起、刚重启、转发失败后的退避期）：只在「拉起宽限期」内吃「可能是在打拼音」的键，
        // 别让拼音字母漏进应用；宽限一过（Server 迟迟不来）就全放行——死键盘比漏字母难看，
        // 而且一律吃掉会表现为「按了没反应」（连不上时按 `-`、数字都没反应）。
        if !self.ensure_connected() {
            let grace = match self.launch_grace_until.get() {
                Some(until) if Instant::now() < until => true,
                Some(_) => {
                    if !self.launch_grace_logged.get() {
                        self.launch_grace_logged.set(true);
                        log(
                            "server still not ready after the launch grace period: letters pass through until it connects",
                        );
                    }
                    false
                }
                None => false,
            };
            let eat = eats_without_server(&event, grace);
            if eat {
                log(&format!(
                    "server not connected, key swallowed: {}",
                    key_label(event.virtual_key, event.character)
                ));
            }
            return eat;
        }
        let Some(next) = self.query_key(&pic, event) else {
            return true;
        };
        self.apply_key_outcome(pic, &event, next)
    }

    /// 向 Server 问一次按键，在引擎借用里做完；调用方再按 [`Next`] 更新文档。
    fn query_key(&self, pic: &Ref<ITfContext>, event: KeyEvent) -> Option<Next> {
        if let Ok(context) = pic.ok() {
            self.shared.set_last_context(Some(context.clone()));
        }
        let mut guard = self.engine.borrow_mut();
        let client = guard.as_mut()?;
        // 组句被应用终止过：先让 Server 清掉残留的拼音（文本已在文档里，交出的丢弃）。
        let response = if self.shared.take_server_stale() {
            client.commit().and_then(|_| client.key(event))
        } else {
            client.key(event)
        };
        Some(match response {
            Ok(KeyReply::Result(response)) => {
                // 「只在候选窗口」模式应用里不放行内拼音（那一行由 Server 画在候选窗口顶部）。
                let preedit = if response.frame.preedit_mode.inline() {
                    preedit_string(&response.frame)
                } else {
                    String::new()
                };
                // 这一记退格之后组句是不是空的，决定下一记自动重复要不要吞掉交给 Server 判
                //（issue #932）。
                //
                // 判据必须能跨连续的多记重复保持为真：第一记把组句删空之后，`follow_frame`
                // 已经把 `composing` 设成 false，第二记进来时它不再是「之前在组句」，光看它
                // 会在第二记就把保护清掉。
                //
                // 所以：还是退格、帧仍为空、且（之前在组句 **或** 上一记刚删空）→ 保持为真。
                // 一旦帧非空（组句又有内容）或换成了别的键，就清掉。
                let emptied = event.virtual_key == VK_BACK.0 as u32
                    && response.frame.is_empty()
                    && (self.shared.composing() || self.shared.emptied_backspace());
                self.shared.set_emptied_backspace(emptied);
                self.shared.follow_frame(&response.frame);
                let association = response.frame.association.clone();
                if let Some(intent) = &association {
                    self.shared.begin_association(intent.request);
                }
                self.shared
                    .candidate_list()
                    .show(&response.frame, pic.ok().ok());
                // 翻译评审的任何键都结束评审（Server 侧已同步结束）。
                self.shared.set_translating(false);
                let consumed = matches!(response.outcome, KeyOutcome::Consumed);
                let m = event.modifiers;
                log(&format!(
                    "key {} ctrl={} alt={} shift={} caps={} en={} candidates={} preedit_len={} commit_len={} consumed={consumed}",
                    key_label(event.virtual_key, event.character),
                    m.ctrl,
                    m.alt,
                    m.shift,
                    m.caps,
                    m.english_mode,
                    response.frame.candidates.items.len(),
                    preedit.chars().count(),
                    response
                        .commit
                        .as_deref()
                        .map_or(0, |text| text.chars().count()),
                ));
                Next::Document {
                    commit: response.commit,
                    preedit,
                    consumed,
                    caret: response.caret,
                    association,
                }
            }
            Ok(KeyReply::NeedSelection { request }) => {
                log(&format!(
                    "translate selection: server asks to read the selection, request={request}"
                ));
                Next::ReadSelection { request }
            }
            Err(error) => {
                log(&format!(
                    "forwarding the key failed, passing it through and reconnecting on the next key: {error}"
                ));
                *guard = None;
                self.last_connect_failure.set(None);
                self.shared.end_composing();
                Next::Abort
            }
        })
    }

    /// 按 Server 结果更新文档或交还应用；返回吃不吃。
    fn apply_key_outcome(&self, pic: Ref<ITfContext>, event: &KeyEvent, next: Next) -> bool {
        // OnTestKeyDown 已声明吃的可打印字符，Server 放行时由输入法自己插入：退回应用的话，企业微信 /
        // 微信 / notepad++ 这类自绘输入框会把它丢掉。功能键（无字符）仍交给应用。
        // 数字 Passthrough 已在 [`Self::preflight_digit`] 里 Test 不吃，一般走不到这里；若仍落到
        // 此臂（有待上屏前缀等），无前缀的数字继续交还应用，不经 InsertTextAtSelection。
        let passthrough_char = event.character.filter(|c| !c.is_control());
        // 带 Ctrl / Alt / Win 的组合（翻译保留键）放行时仍交还应用，别把热键的字母插进文档。
        let insertable = !event.modifiers.has_command_key();
        match (next, passthrough_char) {
            (
                Next::Document {
                    consumed: false,
                    commit,
                    preedit,
                    ..
                },
                Some(c),
            ) if insertable && preedit.is_empty() => {
                if passthrough_digit_to_app(c, commit.as_deref()) {
                    return false;
                }
                let mut text = commit.unwrap_or_default();
                text.push(c);
                self.update_document(pic, Some(text), String::new(), None, None);
                true
            }
            // 放行的功能键：Server 没动缓冲区，交还应用（应用处理这个键时光标可能会移）。
            (
                Next::Document {
                    consumed: false, ..
                },
                _,
            ) => false,
            (
                Next::Document {
                    commit,
                    preedit,
                    caret,
                    association,
                    ..
                },
                _,
            ) => {
                self.update_document(pic, commit, preedit, caret, association);
                true
            }
            // 读选区是异步的：先吃掉这个键，选区文本在回调里发给 Server。
            (Next::ReadSelection { request }, _) => {
                self.read_selection(pic, request);
                true
            }
            (Next::Abort, _) => false,
        }
    }
}

fn is_shift(vk: u32) -> bool {
    [VK_SHIFT, VK_LSHIFT, VK_RSHIFT]
        .iter()
        .any(|code| vk == u32::from(code.0))
}

/// 配置的发音快捷键吃不吃：只在组句时送 Server 取高亮候选，其余时候照常交给应用。
fn pronounce_key(event: &KeyEvent, composing: bool, combo: Option<KeyCombo>) -> bool {
    composing && combo.is_some_and(|combo| combo.matches(event))
}

/// 这一记退格要不要为了「删空保护」吃下来交给 Server 判。
///
/// 只在**上一记刚把组句删空**（`emptied`）时才吃：那之后的自动重复删的是应用里已上屏的字，
/// 得拦下来（issue #932）。
///
/// 其余时候一概不吃 —— 没在组句时的退格本来就是删应用的字，吃掉了会打断系统的自动重复，
/// 长按只删得掉一个字。
fn guard_backspace(event: &KeyEvent, emptied: bool) -> bool {
    event.virtual_key == VK_BACK.0 as u32 && event.repeat && emptied
}

/// 这一记是不是按住不放的自动重复：`lParam` 的 bit 30 表示「消息发出前这个键已经按着了」。
///
/// `tap.rs` 判 Shift 双击时用的是同一个位。退格靠它区分「手一直按着」和「手一下一下点」，
/// 见 issue #932。手动连按每一记都不带这个位，隔多近都照删。
fn is_repeat(lparam: LPARAM) -> bool {
    (lparam.0 >> 30) & 1 != 0
}

/// Server 回的数字结果能否在 Test 阶段直接放行（不吃、不 InsertText）。
fn digit_passthrough_native(next: &Next) -> bool {
    matches!(
        next,
        Next::Document {
            consumed: false,
            commit,
            preedit,
            caret: None,
            ..
        } if preedit.is_empty() && commit.as_ref().is_none_or(|text| text.is_empty())
    ) || matches!(next, Next::Abort)
}

/// Server 回 Passthrough 的 ASCII 数字：无待上屏前缀时真正交还应用，不走 `InsertTextAtSelection`。
fn passthrough_digit_to_app(c: char, commit: Option<&str>) -> bool {
    c.is_ascii_digit() && commit.is_none_or(|text| text.is_empty())
}

/// 连不上 Server 时这个键吃不吃。`grace_active` 是拉起宽限是否还在（见 [`Self::forward_key`] 的调用处）。
///
/// 只有「中文模式下可能是拼音」的字母要吃掉：漏进应用会变成一串字母，比什么都不出更难看——
/// 但只在宽限期内吃：宽限说明自启拉起已在路上，一两秒内就该恢复。标点 / 数字（会话外本来就走
/// Passthrough 交给应用）与英文模式、Caps 亮着时敲的字母都放行——一律吃掉会表现为「按了没反应」，
/// 而且连日志都不留（这就是「中文模式按 `-` 偶发无反应」的成因：断连到重连成功之间的键全被吞了）。
fn eats_without_server(event: &KeyEvent, grace_active: bool) -> bool {
    grace_active
        && !event.modifiers.has_command_key()
        && is_letter(event.virtual_key)
        && !(event.modifiers.caps || event.modifiers.english_mode)
}

/// Ctrl+A：面板停在翻译框时交给 Server 全选框里的字。
fn is_select_all(event: &KeyEvent) -> bool {
    let modifiers = event.modifiers;
    event.virtual_key == 0x41 && modifiers.ctrl && !modifiers.alt && !modifiers.win
}

/// 这个键吃不吃（[`TextService_Impl::would_eat`] 的纯逻辑，便于单测）。
///
/// - 翻译评审中一律吃，交给 Server 定接受 / 取消；
/// - 带 Ctrl / Alt / Win：只有组句中的「修饰键 + 数字」吃（译词 / 删候选），其余归应用（翻译选中文字走保留键）；
/// - 没在组句时 Caps 亮着、或英文模式而这个应用不给英文候选（`english_candidates`）：字母归应用。
///   Server 对它们本来就只是原样上屏，吃了反而让应用收不到按键——Photoshop 画布上的 W / H / V 快捷键就这样失灵；
/// - 字母只有「中文模式、没在组句、按住 Shift 的大写」归应用，其中 V / U / I 仍吃：双拼下是表达式 / 问字入口。
///   `[general] shift_letter = "compose"`（Server 经 [`InputSettings`](qingjian_platform::protocol::InputSettings) 下发）时这种大写也吃：送去 Core 起一段组句，
///   `⇧C` 接 `pan` 才能出「C盘」；组句一开始，后面的 Shift 字母本来就被 `composing` 兜住；
/// - 组句中功能键 / 方向键 / 可打印字符都吃；
/// - 没在组句时数字 / 标点也先「测吃」送去转全角（中英各有一份开关），Server 不转的回 Passthrough 再放行；`?` 是问字前缀。
fn eats_key(
    event: &KeyEvent,
    composing: bool,
    translating: bool,
    shift_letter_compose: bool,
    english_candidates: bool,
) -> bool {
    if translating {
        return true;
    }
    let modifiers = event.modifiers;
    if modifiers.has_command_key() {
        return composing && digit_key(event.virtual_key);
    }
    let vk = event.virtual_key;
    if is_letter(vk) {
        if modifiers.vietnamese_mode {
            return true;
        }
        if !composing && (modifiers.caps || (modifiers.english_mode && !english_candidates)) {
            return false;
        }
        return modifiers.caps
            || modifiers.english_mode
            || !modifiers.shift
            || composing
            || shift_letter_compose
            || is_mode_letter(vk);
    }
    if composing {
        return is_edit(vk) || is_nav(vk) || event.character.is_some_and(|c| !c.is_control());
    }
    if modifiers.vietnamese_mode {
        return is_edit(vk) || event.character.is_some_and(|c| !c.is_control());
    }
    event
        .character
        .is_some_and(|c| c.is_ascii_punctuation() || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use qingjian_platform::KeyCombo;
    use qingjian_platform::protocol::{KeyEvent, KeyModifiers};
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_BACK;

    use super::{
        digit_passthrough_native, eats_key, eats_without_server, guard_backspace,
        passthrough_digit_to_app, pronounce_key,
    };
    use crate::com::key::event::to_key_event;
    use crate::com::service::next::Next;

    /// 中文模式（`caps` / `english_mode` 都灭）。
    const CHINESE: (bool, bool) = (false, false);

    fn key(vk: u32, caps: bool, english_mode: bool) -> qingjian_platform::protocol::KeyEvent {
        let mut event = to_key_event(vk, english_mode);
        event.modifiers.caps = caps;
        event.modifiers.english_mode = english_mode;
        event
    }

    fn with_modifiers(vk: u32, character: char, modifiers: KeyModifiers) -> KeyEvent {
        let mut event = KeyEvent::new(vk, Some(character), modifiers);
        event.modifiers = modifiers;
        event
    }

    #[test]
    fn shifted_letters_without_composition_go_to_the_app() {
        // 中文模式、没在组句：Shift 敲的大写缺省**归应用**（原样打出来）
        let shifted = KeyModifiers {
            shift: true,
            ..KeyModifiers::default()
        };
        assert!(!eats_key(
            &with_modifiers(0x41, 'A', shifted),
            false,
            false,
            false,
            true
        ));
        // `[general] shift_letter = "compose"`：没在组句也吃，送去起一段组句（⇧C 接 pan 出 C盘）
        assert!(eats_key(
            &with_modifiers(0x41, 'A', shifted),
            false,
            false,
            true,
            true
        ));
        // 组句一开始，后面的 Shift 字母就被 `composing` 兜住，一律吃
        assert!(eats_key(
            &with_modifiers(0x41, 'A', shifted),
            true,
            false,
            false,
            true
        ));
        // 双拼下 Shift + V / U / I 是表达式 / 问字入口：没在组句也吃
        assert!(eats_key(
            &with_modifiers(0x56, 'V', shifted),
            false,
            false,
            false,
            true
        ));
        // 不带 Shift 的字母本来就吃
        assert!(eats_key(
            &with_modifiers(0x41, 'a', KeyModifiers::default()),
            false,
            false,
            false,
            true
        ));
        // Caps 亮着（直通大写）没在组句：归应用，组句中照吃（先把敲的拼音原样上屏）
        let caps = KeyModifiers {
            caps: true,
            ..KeyModifiers::default()
        };
        assert!(!eats_key(
            &with_modifiers(0x41, 'A', caps),
            false,
            false,
            false,
            true
        ));
        assert!(eats_key(
            &with_modifiers(0x41, 'A', caps),
            true,
            false,
            false,
            true
        ));
        // 带 Ctrl 的组合键归应用，翻译评审中一律吃
        let ctrl_c = KeyModifiers {
            ctrl: true,
            ..KeyModifiers::default()
        };
        assert!(!eats_key(
            &with_modifiers(0x43, 'c', ctrl_c),
            false,
            false,
            false,
            true
        ));
        assert!(eats_key(
            &with_modifiers(0x43, 'c', ctrl_c),
            false,
            true,
            false,
            true
        ));
    }

    #[test]
    fn english_letters_go_to_the_app_without_english_candidates() {
        let english = KeyModifiers {
            english_mode: true,
            ..KeyModifiers::default()
        };
        let h = with_modifiers(0x48, 'h', english);
        // 不给英文候选（Photoshop 画布上的 H 是抓手工具）：没在组句归应用
        assert!(!eats_key(&h, false, false, false, false));
        // 给英文候选：送去组英文词
        assert!(eats_key(&h, false, false, false, true));
        // 组句中照吃
        assert!(eats_key(&h, true, false, false, false));
    }

    #[test]
    fn letters_are_eaten_only_in_chinese_mode_within_grace() {
        let (caps, english) = CHINESE;
        assert!(eats_without_server(&key(0x41, caps, english), true)); // A
        assert!(!eats_without_server(&key(0x41, true, english), true)); // Caps 亮着是直通英文
        assert!(!eats_without_server(&key(0x41, caps, true), true)); // 英文模式
    }

    /// 宽限一过（或起不出 Server），连拼音字母也放行：死键盘比漏字母难看。
    #[test]
    fn nothing_is_eaten_once_the_launch_grace_expires() {
        let (caps, english) = CHINESE;
        assert!(!eats_without_server(&key(0x41, caps, english), false));
        assert!(!eats_without_server(&key(0x41, false, true), false));
        assert!(!eats_without_server(&key(0xBD, caps, english), false));
    }

    #[test]
    fn punctuation_digits_and_command_keys_go_to_the_app() {
        let (caps, english) = CHINESE;
        // `-`（0xBD）、数字 2、`@`：中文模式会话外都是原样交给应用的键
        assert!(!eats_without_server(&key(0xBD, caps, english), true));
        assert!(!eats_without_server(&key(0x32, caps, english), true));
        assert!(!eats_without_server(&key(0x32, true, english), true));
        // Ctrl+C 这类组合键一律归应用
        let mut combo = key(0x43, caps, english);
        combo.modifiers = KeyModifiers {
            ctrl: true,
            ..combo.modifiers
        };
        assert!(!eats_without_server(&combo, true));
    }

    #[test]
    fn passthrough_digits_go_to_the_app_not_ime_insert() {
        // 无待上屏前缀的数字：真正放行（绿联 IS_NUMERIC_PASSWORD 等光标不跟 InsertText 的场景）
        assert!(passthrough_digit_to_app('3', None));
        assert!(passthrough_digit_to_app('0', Some("")));
        assert!(digit_passthrough_native(&Next::Document {
            consumed: false,
            commit: None,
            preedit: String::new(),
            caret: None,
            association: None,
        }));
        assert!(digit_passthrough_native(&Next::Abort));
        // `-` `=` 等非数字仍由壳插入；有前缀 / 已 Consumed 时不能 Test 放行
        assert!(!passthrough_digit_to_app('-', None));
        assert!(!passthrough_digit_to_app('3', Some("hello")));
        assert!(!digit_passthrough_native(&Next::Document {
            consumed: true,
            commit: None,
            preedit: String::new(),
            caret: None,
            association: None,
        }));
        assert!(!digit_passthrough_native(&Next::Document {
            consumed: false,
            commit: Some("hi".into()),
            preedit: String::new(),
            caret: None,
            association: None,
        }));
    }

    #[test]
    fn pronounce_shortcut_is_forwarded_only_while_composing() {
        let ctrl_alt = KeyModifiers {
            ctrl: true,
            alt: true,
            ..KeyModifiers::default()
        };
        let combo: KeyCombo = "control+option+p".parse().unwrap();
        let press = with_modifiers(0x50, 'p', ctrl_alt);
        assert!(pronounce_key(&press, true, Some(combo)));
        // 没在组句：不接管，应用照常收到这个键
        assert!(!pronounce_key(&press, false, Some(combo)));
        // 缺省不绑定
        assert!(!pronounce_key(&press, true, None));
        // 单按 `p`、Ctrl+P、Ctrl+Alt+Win+P 都不算
        for extra in [
            KeyModifiers::default(),
            KeyModifiers {
                ctrl: true,
                ..KeyModifiers::default()
            },
            KeyModifiers {
                ctrl: true,
                alt: true,
                win: true,
                ..KeyModifiers::default()
            },
        ] {
            assert!(!pronounce_key(
                &with_modifiers(0x50, 'p', extra),
                true,
                Some(combo)
            ));
        }
        // 设置里换成字母组合后按新组合匹配
        let combo: KeyCombo = "ctrl+j".parse().unwrap();
        assert!(pronounce_key(
            &with_modifiers(
                0x4A,
                'j',
                KeyModifiers {
                    ctrl: true,
                    ..KeyModifiers::default()
                }
            ),
            true,
            Some(combo)
        ));
        assert!(!pronounce_key(&press, true, Some(combo)));
    }

    /// 退格的「删空保护」：只有刚删空之后的自动重复才吃。
    ///
    /// 没在组句时长按退格（打一串数字那种）不能被吃 —— 吃了就打断系统的自动重复，
    /// 只删得掉一个字。
    #[test]
    fn repeat_backspace_is_guarded_only_right_after_emptying() {
        let repeat = key(VK_BACK.0 as u32, CHINESE.0, CHINESE.1).with_repeat(true);
        let manual = key(VK_BACK.0 as u32, CHINESE.0, CHINESE.1);

        // 刚把组句删空：自动重复要拦下来
        assert!(guard_backspace(&repeat, true));
        // 没删空过：自动重复放行，让系统自己重复
        assert!(!guard_backspace(&repeat, false));
        // 手动按的一记永远不管是哪一档
        assert!(!guard_backspace(&manual, true));
        assert!(!guard_backspace(&manual, false));
        // 别的键与退格无关
        let other = key(0x41, CHINESE.0, CHINESE.1).with_repeat(true);
        assert!(!guard_backspace(&other, true));
    }
}
