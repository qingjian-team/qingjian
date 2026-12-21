//! 键区动作：把手势识别出的动作落到会话上，并按会话状态重排布局与候选槽。

pub(in crate::keyboard) mod key;

use qingjian_core::SwipeKey;

use crate::gesture::GestureAction;
use crate::keyboard::MobileKeyboard;
use crate::keyboard::delete::press_deleted_tail;
use crate::keyboard::fling::target::FlingTarget;
use crate::layout::{KeyAction, KeySlot, KeyboardLayout};
use crate::panel::expand_button_rect;
use crate::session::ShellCommand;

pub(in crate::keyboard) fn side_punctuation_half(item: &str) -> Option<char> {
    match item {
        "，" | "," => Some(','),
        "。" | "." => Some('.'),
        "？" | "?" => Some('?'),
        "！" | "!" => Some('!'),
        "：" | ":" => Some(':'),
        _ => None,
    }
}

impl MobileKeyboard {
    pub(in crate::keyboard) fn apply_action(
        &mut self,
        action: GestureAction,
        commands: &mut Vec<ShellCommand>,
    ) -> (bool, bool) {
        match action {
            GestureAction::ShiftChanged => (true, false),
            GestureAction::SelectCandidate(index) => {
                let resolved = if let Some((_, down_idx, expected_word)) =
                    self.strip_press_candidate.take()
                    && down_idx == index
                {
                    match self.session.candidates().get(index) {
                        Some(cand) if cand.word == expected_word => Some(index),
                        _ => self
                            .session
                            .candidates()
                            .iter()
                            .position(|cand| cand.word == expected_word),
                    }
                } else {
                    Some(index)
                };
                let Some(target) = resolved else {
                    return (false, false);
                };
                if self.session.is_cloud_tap_guarded(target) {
                    return (false, false);
                }
                commands.extend(self.session.select_candidate(target));
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                (true, false)
            }
            GestureAction::TapSide(index) => {
                let side_slots = self
                    .layout
                    .build_side_slots_scrolled(self.session.pinyin_choices(), self.side_scroll_px)
                    .0;
                let Some(slot) = side_slots.get(index) else {
                    return (false, false);
                };
                if slot.is_pinyin {
                    self.session.pin_pinyin(&slot.label);
                } else {
                    let text = match side_punctuation_half(&slot.label) {
                        Some(half) => self.session.punctuate(half),
                        None => slot.label.clone(),
                    };
                    commands.extend(self.session.commit_symbol(&text));
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                (true, false)
            }
            GestureAction::Key {
                action,
                flicked,
                repeat,
            } => (
                self.apply_key_action(action, flicked, repeat, commands),
                false,
            ),
            GestureAction::MoveCursor(delta) => {
                self.before_backspace = None;
                if delta != 0 && !self.session.is_composing() {
                    commands.push(ShellCommand::MoveCursor(delta));
                }
                (false, false)
            }
            GestureAction::ClearBefore => {
                self.before_backspace = None;
                if let Some(cmd) = self.session.clear_before() {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                (true, false)
            }
            GestureAction::DeleteLine => {
                // 按下那一下从组句里删掉的字母先补回再落定，整行与「撤销」才完整（对齐 e06e162b）
                let at_press = self.session.take_preedit_at_press();
                let current_raw = if self.session.is_composing() {
                    self.session.raw_before_cursor()
                } else {
                    String::new()
                };
                if let Some(tail) = press_deleted_tail(at_press.as_deref(), &current_raw) {
                    self.session.push_drag_chars(&tail);
                }
                if self.session.is_composing()
                    && let Some(cmd) = self.session.settle()
                {
                    commands.push(cmd);
                }
                commands.push(ShellCommand::DeleteLine);
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                (true, false)
            }
            GestureAction::DeleteWord => {
                if self.session.is_composing() {
                    let _ = self.delete_composing_step();
                } else if !self.session.backspace_started_composing() {
                    commands.push(ShellCommand::DeleteWord);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                (true, false)
            }
            GestureAction::EditAction(action) => {
                if !self.session.is_composing() {
                    commands.push(ShellCommand::Edit(action));
                }
                (false, true)
            }
            GestureAction::BeginDeleteDrag => {
                self.drag_deleted.clear();
                let at_press = self.session.take_preedit_at_press();
                let current_raw = if self.session.is_composing() {
                    self.session.raw_before_cursor()
                } else {
                    String::new()
                };
                self.drag_preedit_before = at_press
                    .clone()
                    .or_else(|| self.session.is_composing().then(|| current_raw.clone()));
                self.drag_press_tail = if self.drag_preedit_before.is_some() {
                    press_deleted_tail(at_press.as_deref(), &current_raw)
                } else {
                    None
                };
                self.drag_before = if self.drag_preedit_before.is_some() {
                    None
                } else {
                    self.before_backspace.clone()
                };
                (true, true)
            }
            GestureAction::MoveDeletePointer(delta) => {
                if delta > 0 {
                    let steps = delta as u32;
                    if self.drag_preedit_before.is_some() {
                        // 从组句起手的拖删：拼音删空就到此为止，绝不越界删正文
                        for _ in 0..steps {
                            if !self.delete_composing_step() {
                                break;
                            }
                        }
                        self.gesture.reset_candidate_scroll();
                        self.candidates_dirty = true;
                        (true, false)
                    } else if self.session.is_composing() {
                        for _ in 0..steps {
                            if !self.delete_composing_step() {
                                break;
                            }
                        }
                        self.gesture.reset_candidate_scroll();
                        self.candidates_dirty = true;
                        (true, false)
                    } else {
                        commands.push(ShellCommand::DeleteDragStep(steps));
                        (false, false)
                    }
                } else if delta < 0 {
                    let mut changed = false;
                    for _ in 0..delta.unsigned_abs() {
                        let Some(entry) = self.drag_deleted.pop() else {
                            break;
                        };
                        if entry.text.is_empty() {
                            continue;
                        }
                        if entry.composing {
                            self.session.push_drag_chars(&entry.text);
                            changed = true;
                        } else {
                            commands.push(ShellCommand::CommitText(entry.text));
                        }
                    }
                    if changed {
                        self.gesture.reset_candidate_scroll();
                        self.candidates_dirty = true;
                    }
                    (changed, false)
                } else {
                    (false, false)
                }
            }
            GestureAction::EndDeleteDrag => {
                let preedit_before = self.drag_preedit_before.take();
                self.drag_press_tail = None;
                self.before_backspace = None;
                if preedit_before.is_none() {
                    commands.push(ShellCommand::EndDeleteDrag);
                } else {
                    self.drag_before = None;
                    self.drag_deleted.clear();
                }
                (false, false)
            }
            GestureAction::Swipe(trace) => {
                let swipe_keys: Vec<SwipeKey> = self
                    .layout
                    .keys
                    .iter()
                    .filter_map(|slot| match slot.action {
                        KeyAction::Letter { ch, .. } => Some(SwipeKey {
                            letter: ch,
                            x: slot.x + slot.width * 0.5,
                            y: slot.y + slot.height * 0.5,
                            width: slot.width,
                            height: slot.height,
                        }),
                        _ => None,
                    })
                    .collect();
                let shift = self.gesture.shift();
                if let Some(cmd) = self.session.apply_swipe(&trace, &swipe_keys, shift) {
                    commands.push(cmd);
                    self.gesture.consume_letter_shift();
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                (true, false)
            }
            GestureAction::LongPressKey {
                pointer_id,
                key_id,
                down_x,
                down_y,
            } => {
                // 长按动作回车直接上屏换行并吃掉这一笔，抬手不再执行动作。Android 直接
                // commitText "\n" 不经编辑器动作；iOS 的聊天应用会把插入的 "\n" 当发送，用 "\r"。
                if !self.session.is_composing()
                    && self
                        .layout
                        .keys
                        .get(key_id)
                        .is_some_and(KeySlot::is_action_return)
                {
                    let newline = if cfg!(target_os = "ios") { "\r" } else { "\n" };
                    self.gesture.cancel_pointer(pointer_id);
                    commands.push(ShellCommand::CommitText(newline.to_owned()));
                    self.gesture.reset_candidate_scroll();
                    self.candidates_dirty = true;
                    return (true, true);
                }
                let opened = self.open_key_choice_popup(pointer_id, key_id, down_x, down_y);
                (opened, opened)
            }
            GestureAction::LongPressCandidate {
                pointer_id,
                candidate_index,
                down_x,
            } => {
                let opened = self.open_candidate_choice_popup(pointer_id, candidate_index, down_x);
                (opened, opened)
            }
            GestureAction::SpaceHold { pointer_id } => {
                if self.gesture.config().voice_hold_space {
                    self.voice_hold_pointer = Some(pointer_id);
                    commands.push(ShellCommand::VoiceHoldStart);
                    (true, true)
                } else if self.gesture.enter_cursor_mode(pointer_id) {
                    (true, true)
                } else {
                    (false, false)
                }
            }
            GestureAction::CandidateFling {
                velocity_px_s,
                time_ms,
            } => {
                self.start_fling_if_fast(
                    FlingTarget::CandidateStrip,
                    velocity_px_s,
                    time_ms,
                    time_ms,
                );
                (false, false)
            }
        }
    }

    pub(in crate::keyboard) fn rebuild_layout(&mut self) {
        self.layout = KeyboardLayout::build(self.mode, self.metrics, &self.layout_spec);
        self.candidates_dirty = true;
        self.surface.invalidate();
    }

    pub(in crate::keyboard) fn ensure_candidate_slots(&mut self) {
        let scroll = self.gesture.candidate_scroll_px();
        let text_scale = self.layout_spec.text_scale();
        let (slots, max_scroll) = self.surface.layout_candidates(
            &self.layout,
            &self.palette,
            self.session.candidates(),
            !self.session.preedit().is_empty(),
            scroll,
            text_scale,
        );
        self.gesture.set_max_candidate_scroll(max_scroll);
        let clamped_scroll = self.gesture.candidate_scroll_px();
        if (clamped_scroll - scroll).abs() >= 0.5 {
            let (relaid, _) = self.surface.layout_candidates(
                &self.layout,
                &self.palette,
                self.session.candidates(),
                !self.session.preedit().is_empty(),
                clamped_scroll,
                text_scale,
            );
            self.candidate_slots = relaid;
        } else {
            self.candidate_slots = slots;
        }
        self.candidates_dirty = false;
        if !self.panel.is_open() && !self.resizing {
            let (expand_x, _, _, _) = expand_button_rect(&self.layout);
            let visible: Vec<usize> = self
                .candidate_slots
                .iter()
                .filter(|slot| slot.x + slot.width > 0.0 && slot.x < expand_x)
                .map(|slot| slot.index)
                .collect();
            self.session.note_displayed_indices(&visible);
        }
    }
}
