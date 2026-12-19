//! Linux 事件决策；Fcitx 插件只报告事实并应用返回值。
use super::{
    Router,
    key::{Effect, codes},
};
use qingjian_platform::protocol::linux::{DisplayIdentity, LinuxEvent, LinuxRequest};
use qingjian_platform::protocol::{KeyOutcome, ServerMessage, SessionId};

impl Router {
    pub(super) fn linux_event(&mut self, request: LinuxRequest) -> Option<ServerMessage> {
        let session = request.session;
        if !self.sessions.contains_key(&session) {
            return None;
        }
        let mut outcome = KeyOutcome::Passthrough;
        let mut commit = None;
        let mut switched = None;
        match request.event {
            LinuxEvent::Reset => {
                if self.focused == Some(session) {
                    self.end_translation();
                }
                self.discard_session(session);
            }
            LinuxEvent::Capabilities(caps) => {
                let disabled = caps.password || caps.disabled;
                let private = disabled || caps.sensitive;
                if self.sessions[&session].capabilities != Some(caps) {
                    // 即使 Sensitive → Password 仍为 private，也必须丢弃全部旧输入。
                    self.discard_session(session);
                    self.set_privacy(session, private);
                    let info = self.sessions.get_mut(&session)?;
                    info.capabilities = Some(caps);
                    info.disabled = disabled;
                }
            }
            LinuxEvent::Focus { focused } => {
                let info = self.sessions.get_mut(&session)?;
                let was_active = info.active;
                info.active = focused;
                info.clear_switch_state();
                info.display_frame = None;
                info.last_frame = None;
                if !focused && self.focused == Some(session) {
                    self.end_translation();
                    self.stop_rescoring();
                    self.engine.note_displayed(std::iter::empty());
                    self.engine.cancel_prediction();
                }
                if focused {
                    let was_focused = self.focused == Some(session);
                    self.ensure_focus(session);
                    if was_focused && !was_active {
                        self.request_current_prediction();
                    }
                }
            }
            LinuxEvent::Deactivate {
                focus_out,
                client_preedit,
                capability_changed,
            } => {
                if self.focused == Some(session) {
                    self.end_translation();
                }
                if capability_changed || self.sessions[&session].disabled {
                    self.discard_session(session);
                } else {
                    self.ensure_focus(session);
                    let text =
                        (!self.engine.composition().is_empty()).then(|| self.engine.take_raw());
                    if !(focus_out && client_preedit) {
                        commit = text;
                    }
                    self.reset_composition();
                }
                let info = self.sessions.get_mut(&session)?;
                info.active = false;
                info.clear_switch_state();
                info.display_frame = None;
                info.last_frame = None;
                self.flush_learning();
            }
            LinuxEvent::Key {
                mut event,
                release,
                surrounding,
                selection_supported,
            } => {
                if self.sessions[&session].disabled
                    || self.sessions[&session].capabilities.is_none()
                {
                    return Some(ServerMessage::KeyResult {
                        session,
                        outcome,
                        commit,
                        frame: Default::default(),
                        english: None,
                        caret: None,
                    });
                }
                self.ensure_focus(session);
                self.notice = None;
                if !release && self.translation.is_some() {
                    let (outcome, commit) = self.review_translation(&event);
                    return Some(ServerMessage::KeyResult {
                        session,
                        outcome,
                        commit,
                        frame: self.current_frame(),
                        english: None,
                        caret: None,
                    });
                }
                if !release
                    && selection_supported
                    && self.engine.composition().is_empty()
                    && self.engine.prediction_enabled()
                    && !self.sessions[&session].private
                    && self.sessions[&session].active
                    && self.matches_translate_combo(&event)
                {
                    return Some(self.request_selection(session));
                }
                if release && self.translation.is_some() {
                    return Some(ServerMessage::KeyResult {
                        session,
                        outcome,
                        commit,
                        frame: self.current_frame(),
                        english: None,
                        caret: None,
                    });
                }
                let surrounding = (!self.sessions[&session].private)
                    .then_some(surrounding)
                    .flatten()
                    .map(Into::into);
                let keys = self.config.switch_keys();
                let info = self.sessions.get_mut(&session)?;
                if release {
                    // 只有单击切换键本身的抬起才可能切换；普通键抬起不消费待定状态
                    // （打完字母还没松手就点 Shift 的快速输入仍需切换）。
                    if info.switch_down == Some(event.virtual_key) {
                        info.switch_down = None;
                        if info.switch_tap.take() == Some(event.virtual_key) {
                            commit = self.toggle_english(session);
                            switched = Some(self.sessions[&session].english);
                            // 切换照做，但这次抬起不吃（保持 Passthrough）：切换键是修饰键，
                            // GNOME Wayland 只对通过输入法过滤的事件更新 text-input 客户端的
                            // 修饰键状态；吃掉抬起会让客户端里的 Shift / Ctrl 一直按着。
                        }
                    } else if info.switch_tap_blocked == Some(event.virtual_key) {
                        info.switch_tap_blocked = None;
                    }
                } else if keys.ctrl_alt_space && codes::is_ctrl_alt_space(&event) {
                    info.clear_switch_state();
                    commit = self.toggle_english(session);
                    switched = Some(self.sessions[&session].english);
                    outcome = KeyOutcome::Consumed;
                } else {
                    let tap = codes::switch_tap(keys, &event);
                    if let Some(vk) = tap {
                        info.switch_down = Some(vk);
                        if info.switch_tap_blocked == Some(vk) {
                            info.switch_tap_blocked = None;
                            info.switch_tap = None;
                        } else {
                            info.switch_tap = Some(vk);
                        }
                    } else {
                        if !codes::is_tap_modifier(event.virtual_key)
                            && let Some(modifier) = codes::pressed_switch_modifier(keys, &event)
                            && info.switch_down != Some(modifier)
                        {
                            info.switch_tap_blocked = Some(modifier);
                        }
                        info.switch_tap = None;
                    }
                    event.modifiers.english_mode = info.english;
                    if !codes::is_tap_modifier(event.virtual_key)
                        && !self.engine.composition().is_empty()
                        && self.config.cloud_enabled
                        && self.engine.prediction_enabled()
                        && self.matches_predict_combo(&event)
                    {
                        // 组合键一按就吃掉，联想没发出去也不还给应用（与 Windows 壳一致）；
                        // 显式要求刷新时回到第一页，让新的 AI 首选可以置顶。
                        if self.request_manual_prediction(surrounding) {
                            self.highlight = 0;
                            self.navigated = false;
                        }
                        outcome = KeyOutcome::Consumed;
                    } else {
                        let was_empty = self.engine.composition().is_empty();
                        let effect = if codes::is_tap_modifier(event.virtual_key) {
                            Effect::Passthrough
                        } else {
                            self.apply_key(&event)
                        };
                        match effect {
                            Effect::Changed(text) => {
                                if !self.engine.composition().is_empty() {
                                    // 只在起组句那一键采应用光标前文（与 macOS / Windows 对齐）：
                                    // Qt6 / Wayland 等应用把行内拼音写进文本缓冲后，`surroundingText()` 会带上当前 preedit，
                                    // 组句中途反复覆盖会把原始拼音塞给模型、破坏上下文重排。
                                    if was_empty {
                                        self.set_surrounding_before(
                                            surrounding.as_ref().map(|item| item.before.as_str()),
                                        );
                                    }
                                    if let Some(committed) =
                                        text.as_deref().filter(|committed| !committed.is_empty())
                                    {
                                        self.append_surrounding_before(committed);
                                    }
                                }
                                self.recompose(surrounding);
                                commit = text;
                                outcome = KeyOutcome::Consumed;
                            }
                            Effect::Navigated => outcome = KeyOutcome::Consumed,
                            Effect::Passthrough => {}
                        }
                    }
                }
            }
            LinuxEvent::Candidate { identity, index } => {
                if self.valid_panel_event(session, &identity) && index < self.config.page_size {
                    if self.translation.is_some() {
                        if index == 0 {
                            commit = self.translation.as_ref().and_then(|job| job.result.clone());
                            if commit.is_some() {
                                self.end_translation();
                            }
                        }
                        outcome = KeyOutcome::Consumed;
                    } else {
                        let offset = self.highlight / self.config.page_size * self.config.page_size;
                        commit = self.commit_index(offset + index);
                        if commit.is_some() {
                            if let Some(text) = commit.as_deref().filter(|text| !text.is_empty())
                                && !self.engine.composition().is_empty()
                            {
                                self.append_surrounding_before(text);
                            }
                            self.recompose(None);
                            outcome = KeyOutcome::Consumed;
                        }
                    }
                }
            }
            LinuxEvent::Selection { request, text } => {
                outcome = self.receive_selection(session, request, text);
            }
            LinuxEvent::Page { identity, next } => {
                if self.valid_panel_event(session, &identity) {
                    self.page(if next { 1 } else { -1 });
                    outcome = KeyOutcome::Consumed;
                }
            }
        }
        let frame = if self.focused == Some(session) && !self.sessions[&session].disabled {
            self.current_frame()
        } else {
            Default::default()
        };
        // 选词没选完一段拼音时 Core 把词留在组句里、上屏文本是空串
        let commit = commit.filter(|text| !text.is_empty());
        Some(ServerMessage::KeyResult {
            session,
            outcome,
            commit,
            frame,
            english: switched,
            caret: None,
        })
    }

    pub(super) fn valid_panel_event(&self, session: SessionId, identity: &DisplayIdentity) -> bool {
        let Some(info) = self.sessions.get(&session) else {
            return false;
        };
        self.focused == Some(session)
            && info.active
            && !info.disabled
            && info.display_identity.as_ref() == Some(identity)
    }

    /// 切换中英：组句中的拼音原样上屏。
    fn toggle_english(&mut self, session: SessionId) -> Option<String> {
        let info = self.sessions.get_mut(&session).expect("known session");
        info.english = !info.english;
        let commit = (!self.engine.composition().is_empty()).then(|| self.engine.take_raw());
        self.reset_composition();
        commit
    }

    fn discard_session(&mut self, session: SessionId) {
        let info = self.sessions.get_mut(&session).expect("known session");
        info.clear_switch_state();
        info.display_frame = None;
        info.last_frame = None;
        info.composed = None;
        info.highlight = 0;
        info.navigated = false;
        if let Some(identity) = &mut info.display_identity {
            self.display_revision += 1;
            identity.revision = self.display_revision;
        }
        if self.focused == Some(session) {
            self.stop_rescoring();
            self.engine.discard_input();
            self.composed = None;
            self.sentence = None;
            self.notice = None;
            self.highlight = 0;
            self.navigated = false;
        } else {
            info.engine.discard_input();
        }
    }
}
