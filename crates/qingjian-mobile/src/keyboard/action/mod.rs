//! 键区动作：把手势识别出的动作落到会话上，并按会话状态重排布局与候选槽。

pub(in crate::keyboard) mod key;

use qingjian_core::{SwipeKey, SwipePoint};

use crate::gesture::GestureAction;
use crate::keyboard::MobileKeyboard;
use crate::keyboard::delete::press_deleted_tail;
use crate::keyboard::fling::target::FlingTarget;
use crate::layout::{KeyAction, KeySlot, KeyboardLayout};
use crate::panel::expand_button_rect;
use crate::session::ShellCommand;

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
                    let text = self.session.side_symbol(&slot.label);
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
                touch_hint,
            } => (
                self.apply_key_action(action, flicked, repeat, touch_hint, commands),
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
                let swipe_keys = build_swipe_keys(&self.layout.keys, &trace);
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

/// 重复键优先级：`(起落点命中数, 到轨迹折线最小平方距离, 到起落点最小平方距离)`。
type SwipeRank = (u8, f32, f32);

/// 从当前布局提取滑行解码键位：分体键盘若存在重复字母键（如左右 `G` / `V`），
/// 优先保留轨迹起落点命中的键帽，其余按键中心到轨迹折线的最小平方距离择近保留，
/// 保证每个字母只传给 Core 一份坐标。
pub(crate) fn build_swipe_keys(keys: &[KeySlot], trace: &[SwipePoint]) -> Vec<SwipeKey> {
    let endpoints = (!trace.is_empty()).then(|| {
        let start = trace[0];
        let end = trace[trace.len() - 1];
        (
            start,
            end,
            endpoint_key_index(keys, start),
            endpoint_key_index(keys, end),
        )
    });
    let rank_of = |idx: usize, key: &SwipeKey| -> SwipeRank {
        let Some((start, end, start_key, end_key)) = endpoints else {
            return (0, f32::INFINITY, f32::INFINITY);
        };
        let hits = u8::from(start_key == Some(idx)) + u8::from(end_key == Some(idx));
        let trace_dist_sq = point_to_trace_dist_sq(key.x, key.y, trace);
        let endpoint_dist_sq =
            point_dist_sq(key.x, key.y, start).min(point_dist_sq(key.x, key.y, end));
        (hits, trace_dist_sq, endpoint_dist_sq)
    };

    let mut result: Vec<(char, usize, SwipeKey, Option<SwipeRank>)> =
        Vec::with_capacity(keys.len());
    for (idx, slot) in keys.iter().enumerate() {
        let KeyAction::Letter { ch, .. } = slot.action else {
            continue;
        };
        let candidate = SwipeKey {
            letter: ch,
            x: slot.x + slot.width * 0.5,
            y: slot.y + slot.height * 0.5,
            width: slot.width,
            height: slot.height,
        };
        let lower = ch.to_ascii_lowercase();
        if let Some(existing) = result.iter_mut().find(|(key, _, _, _)| *key == lower) {
            if endpoints.is_some() {
                let existing_rank = *existing
                    .3
                    .get_or_insert_with(|| rank_of(existing.1, &existing.2));
                let candidate_rank = rank_of(idx, &candidate);
                if is_better_swipe_rank(candidate_rank, existing_rank) {
                    existing.1 = idx;
                    existing.2 = candidate;
                    existing.3 = Some(candidate_rank);
                }
            }
        } else {
            result.push((lower, idx, candidate, None));
        }
    }
    result.into_iter().map(|(_, _, key, _)| key).collect()
}

/// 定位起落点命中的键槽：先做键帽矩形精确命中，落在键缝或中缝边缘时在半键宽容错内取最近键帽。
fn endpoint_key_index(keys: &[KeySlot], point: SwipePoint) -> Option<usize> {
    if let Some(idx) = keys.iter().position(|slot| slot.contains(point.x, point.y)) {
        return Some(idx);
    }
    keys.iter()
        .enumerate()
        .filter_map(|(idx, slot)| {
            let max_gap = slot.width.min(slot.height) * 0.5;
            let dx = (slot.x - point.x)
                .max(point.x - (slot.x + slot.width))
                .max(0.0);
            let dy = (slot.y - point.y)
                .max(point.y - (slot.y + slot.height))
                .max(0.0);
            let dist_sq = dx * dx + dy * dy;
            (dist_sq <= max_gap * max_gap).then_some((idx, dist_sq))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(idx, _)| idx)
}

fn is_better_swipe_rank(candidate: SwipeRank, current: SwipeRank) -> bool {
    if candidate.0 != current.0 {
        return candidate.0 > current.0;
    }
    if candidate.0 > 0 {
        if (candidate.2 - current.2).abs() > 1.0 {
            return candidate.2 < current.2;
        }
        return candidate.1 < current.1;
    }
    if (candidate.1 - current.1).abs() > 1.0 {
        candidate.1 < current.1
    } else {
        candidate.2 < current.2
    }
}

fn point_dist_sq(px: f32, py: f32, target: SwipePoint) -> f32 {
    let dx = px - target.x;
    let dy = py - target.y;
    dx * dx + dy * dy
}

fn point_to_trace_dist_sq(px: f32, py: f32, trace: &[SwipePoint]) -> f32 {
    match trace {
        [] => f32::INFINITY,
        [only] => point_dist_sq(px, py, *only),
        points => points
            .windows(2)
            .map(|seg| point_to_segment_dist_sq(px, py, seg[0], seg[1]))
            .fold(f32::INFINITY, f32::min),
    }
}

fn point_to_segment_dist_sq(px: f32, py: f32, a: SwipePoint, b: SwipePoint) -> f32 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= f32::EPSILON {
        return point_dist_sq(px, py, a);
    }
    let t = (((px - a.x) * abx + (py - a.y) * aby) / len_sq).clamp(0.0, 1.0);
    let proj_x = a.x + abx * t;
    let proj_y = a.y + aby * t;
    let dx = px - proj_x;
    let dy = py - proj_y;
    dx * dx + dy * dy
}
