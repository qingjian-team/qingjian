//! 手指按下：选中键、起判长按与连删、多指快打的处理。

use bamboo_slip::TouchEvent;
use qingjian_core::SwipePoint;

use crate::layout::{CandidateSlot, KeyAction, KeyboardLayout, KeyboardMode};
use crate::session::InputLanguage;

use crate::gesture::action::{GestureAction, letter_down_edit_action};
use crate::gesture::pointer::{DragLedger, FlickDir, PointerTarget};
use crate::gesture::spatial::compute_touch_hint;

use crate::gesture::tracker::GestureTracker;
use crate::gesture::tracker::LONG_PRESS_MS;
use crate::gesture::tracker::REPEAT_INITIAL_MS;
use crate::gesture::tracker::SWIPE_START_KEYS;
use crate::gesture::tracker::VOICE_HOLD_MS;
use crate::gesture::tracker::has_long_press_choices;
use crate::gesture::tracker::is_rollover_committable;

impl GestureTracker {
    pub(in crate::gesture::tracker) fn on_down(
        &mut self,
        event: TouchEvent,
        layout: &KeyboardLayout,
        candidates: &[CandidateSlot],
        pinyin_choices: &[String],
        composing: bool,
    ) -> (bool, bool, Vec<GestureAction>) {
        let mut actions = Vec::new();
        // 滑行激活期忽略第二根手指；未滑开时第二根手指落下视为多指快打，取消本次滑行候选
        if self.swipe_active {
            return (false, false, actions);
        }
        if self.swipe_pointer.is_some() {
            self.clear_swipe();
        }
        if layout.in_strip(event.y) {
            let down_candidate = candidates
                .iter()
                .find(|slot| slot.contains(event.x, event.y))
                .map(|slot| slot.index);
            self.highlighted_candidate = down_candidate;
            self.pointers.insert(
                event.id,
                PointerTarget::Strip {
                    start_x: event.x,
                    start_scroll: self.candidate_scroll_px,
                    down_candidate,
                    dragged: false,
                    last_x: event.x,
                    last_ms: event.time_ms,
                    velocity_px_s: 0.0,
                },
            );
            if down_candidate.is_some() {
                self.pending_long_press =
                    Some((event.id, event.time_ms.saturating_add(LONG_PRESS_MS)));
            }
            return (down_candidate.is_some(), down_candidate.is_some(), actions);
        }

        if let Some(side) = layout.hit_side(event.x, event.y, pinyin_choices) {
            self.pointers
                .insert(event.id, PointerTarget::Side { index: side.index });
            return (true, true, actions);
        }

        let Some(key_id) = layout.hit_key(event.x, event.y) else {
            return (false, false, actions);
        };

        // 双拇指高速重叠输入：第二根手指落下时，立即提前提交前一根手指按着但尚未抬手的输入键，避免丢键或乱序
        let active_swipe_id = self.swipe_active.then_some(self.swipe_pointer).flatten();
        for (pid, target) in &mut self.pointers {
            if active_swipe_id == Some(*pid) {
                continue;
            }
            if let PointerTarget::Key {
                key_id: prev_id,
                down_x: prev_x,
                down_y: prev_y,
                flick_dir,
                cursor_mode: false,
                delete_drag: false,
                triggered,
                ..
            } = target
                && !*triggered
                && let Some(prev_slot) = layout.keys.get(*prev_id)
                && is_rollover_committable(&prev_slot.action)
            {
                *triggered = true;
                if self.pending_long_press.is_some_and(|(id, _)| id == *pid) {
                    self.pending_long_press = None;
                }
                if *flick_dir == FlickDir::Down
                    && let KeyAction::Letter { ch, .. } = &prev_slot.action
                    && let Some(edit) = letter_down_edit_action(*ch)
                {
                    actions.push(GestureAction::EditAction(edit));
                } else {
                    // 高速重叠连打时，第二根手指已经落下，九宫格数字键按正常点按提交，避免拇指移向下键带出的微小上移误触出数字打断整句
                    let commit_flicked = if composing
                        && matches!(
                            prev_slot.action,
                            KeyAction::NineKeyDigit(_) | KeyAction::StrokeKey { .. }
                        ) {
                        false
                    } else {
                        *flick_dir == FlickDir::Up
                    };
                    actions.push(GestureAction::Key {
                        action: prev_slot.action.clone(),
                        flicked: commit_flicked,
                        repeat: false,
                        touch_hint: (!commit_flicked)
                            .then(|| compute_touch_hint(layout, *prev_id, *prev_x, *prev_y))
                            .flatten(),
                    });
                }
            }
        }

        let mut triggered = false;
        let mut arm_long_press = false;
        let mut arm_space_hold = false;
        if let Some(slot) = layout.keys.get(key_id) {
            arm_long_press =
                has_long_press_choices(&slot.action) || (!composing && slot.is_action_return());
            arm_space_hold = (self.config.voice_hold_space || self.config.space_cursor)
                && matches!(slot.action, KeyAction::Space);
            match &slot.action {
                KeyAction::Backspace => {
                    triggered = true;
                    actions.push(GestureAction::Key {
                        action: KeyAction::Backspace,
                        flicked: false,
                        repeat: false,
                        touch_hint: None,
                    });
                    self.backspace_repeat =
                        Some((event.id, event.time_ms.saturating_add(REPEAT_INITIAL_MS)));
                }
                KeyAction::Shift => {
                    triggered = true;
                    // 空闲态或英文组句切大小写；中文全键盘 / 双拼组句中变为手动分词键
                    if !composing || layout.language == InputLanguage::English {
                        self.shift.tap(event.time_ms, &mut self.last_shift_ms);
                        actions.push(GestureAction::ShiftChanged);
                    } else if layout.language == InputLanguage::Chinese
                        && matches!(layout.mode, KeyboardMode::Qwerty | KeyboardMode::Shuangpin)
                    {
                        actions.push(GestureAction::Key {
                            action: KeyAction::Separator,
                            flicked: false,
                            repeat: false,
                            touch_hint: None,
                        });
                    }
                }
                KeyAction::Globe => {
                    triggered = true;
                    actions.push(GestureAction::Key {
                        action: KeyAction::Globe,
                        flicked: false,
                        repeat: false,
                        touch_hint: None,
                    });
                }
                KeyAction::Letter { .. }
                    if self.allows_swipe(layout) && self.pointers.is_empty() =>
                {
                    self.swipe_pointer = Some(event.id);
                    self.swipe_threshold_px = slot.width * SWIPE_START_KEYS;
                    self.swipe_active = false;
                    self.swipe_points.clear();
                    self.swipe_points.push(SwipePoint {
                        x: event.x,
                        y: event.y,
                    });
                }
                _ => {}
            }
        }

        // 九宫格中文组句中禁止数字键上滑出数字：真机日志显示从下排 `8` 快打赶往上排 `3` 时，
        // 拇指 46ms 内常带出 (+23, -40)pt 的斜上滑，若触发数字上滑会把半截句子强行顶上屏（如 `我就8`）；
        // 非组句空闲态仍保留九键上滑出数字，组句中想输入单个数字或字母仍可长按弹出选择气泡。
        let disable_flick = composing
            && layout.keys.get(key_id).is_some_and(|slot| {
                matches!(
                    slot.action,
                    KeyAction::NineKeyDigit(_) | KeyAction::StrokeKey { .. }
                )
            });

        self.pointers.insert(
            event.id,
            PointerTarget::Key {
                key_id,
                down_x: event.x,
                down_y: event.y,
                flick_dir: FlickDir::None,
                flick_broken: disable_flick,
                cursor_mode: false,
                cursor_anchor_x: event.x,
                delete_drag: false,
                delete_ledger: DragLedger::default(),
                triggered,
            },
        );
        if arm_long_press && !triggered {
            self.pending_long_press = Some((event.id, event.time_ms.saturating_add(LONG_PRESS_MS)));
        }
        if arm_space_hold && !triggered {
            let hold_ms = if self.config.voice_hold_space {
                VOICE_HOLD_MS
            } else {
                LONG_PRESS_MS
            };
            self.pending_space_hold = Some((event.id, event.time_ms.saturating_add(hold_ms)));
        }
        (true, true, actions)
    }
}
