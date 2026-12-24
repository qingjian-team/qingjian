//! 手指移动：上滑角标、删除键划键与拖删、空格移光标、滑行输入与候选条拖动。

use bamboo_slip::TouchEvent;
use qingjian_core::SwipePoint;

use crate::layout::{KeyAction, KeyboardLayout, KeyboardMode};
use crate::session::InputLanguage;

use crate::gesture::action::{GestureAction, letter_down_edit_action};
use crate::gesture::pointer::{DragLedger, FlickDir, PointerTarget};

use crate::gesture::tracker::CURSOR_STEP_PT;
use crate::gesture::tracker::DELETE_STEP_PT;
use crate::gesture::tracker::FLICK_SLOPE;
use crate::gesture::tracker::FLICK_UP_PT;
use crate::gesture::tracker::GestureTracker;
use crate::gesture::tracker::NINE_KEY_FLICK_SLOPE;
use crate::gesture::tracker::NINE_KEY_FLICK_UP_PT;
use crate::gesture::tracker::STRIP_DRAG_PT;
use crate::gesture::tracker::TRACK_SLOP_PT;

impl GestureTracker {
    pub(in crate::gesture::tracker) fn on_move(
        &mut self,
        event: TouchEvent,
        layout: &KeyboardLayout,
        composing: bool,
    ) -> (bool, bool, Vec<GestureAction>) {
        // 先追踪滑行轨迹（如果当前手指是滑行候选）
        if self.swipe_pointer == Some(event.id) {
            let add_point = self.swipe_points.last().is_none_or(|last| {
                let dx = event.x - last.x;
                let dy = event.y - last.y;
                dx * dx + dy * dy >= 1.0
            });
            if add_point {
                self.swipe_points.push(SwipePoint {
                    x: event.x,
                    y: event.y,
                });
            }
            if self.swipe_active {
                return (false, add_point, Vec::new());
            }
        }

        let Some(target) = self.pointers.get_mut(&event.id) else {
            return (false, false, Vec::new());
        };
        let mut actions = Vec::new();
        let mut haptic = false;

        match target {
            PointerTarget::Strip {
                start_x,
                start_scroll,
                dragged,
                last_x,
                last_ms,
                velocity_px_s,
                ..
            } => {
                let dt_ms = event.time_ms.saturating_sub(*last_ms);
                if dt_ms > 0 {
                    let inst_v = -((event.x - *last_x) / (dt_ms as f32 / 1000.0));
                    *velocity_px_s = if velocity_px_s.abs() < 1.0 {
                        inst_v
                    } else {
                        *velocity_px_s * 0.4 + inst_v * 0.6
                    };
                    *last_x = event.x;
                    *last_ms = event.time_ms;
                }
                let dx = event.x - *start_x;
                if dx.abs() >= STRIP_DRAG_PT * layout.scale {
                    *dragged = true;
                    self.highlighted_candidate = None;
                    if self
                        .pending_long_press
                        .is_some_and(|(id, _)| id == event.id)
                    {
                        self.pending_long_press = None;
                    }
                }
                if *dragged {
                    let next_scroll = (*start_scroll - dx).clamp(0.0, self.max_candidate_scroll_px);
                    let changed = (next_scroll - self.candidate_scroll_px).abs() >= 0.5;
                    self.candidate_scroll_px = next_scroll;
                    return (false, changed, actions);
                }
                (false, false, actions)
            }
            PointerTarget::Key {
                key_id,
                down_x,
                down_y,
                flick_dir,
                flick_broken,
                cursor_mode,
                cursor_anchor_x,
                delete_drag,
                delete_ledger,
                triggered,
            } => {
                let Some(slot) = layout.keys.get(*key_id) else {
                    return (false, false, actions);
                };

                // 1) 空格横滑逐字移动光标
                if matches!(slot.action, KeyAction::Space) && self.config.space_cursor {
                    let step = CURSOR_STEP_PT * layout.scale;
                    let dx = event.x - *cursor_anchor_x;
                    let dy = event.y - *down_y;
                    let mut changed = false;
                    if !*cursor_mode && dx.abs() > step && dx.abs() > dy.abs() {
                        *cursor_mode = true;
                        if self
                            .pending_space_hold
                            .is_some_and(|(id, _)| id == event.id)
                        {
                            self.pending_space_hold = None;
                        }
                        haptic = true;
                        changed = true;
                    }
                    if *cursor_mode {
                        let steps = (dx / step) as i32;
                        if steps != 0 {
                            *cursor_anchor_x += steps as f32 * step;
                            actions.push(GestureAction::MoveCursor(steps));
                            haptic = true;
                        }
                    }
                    return (haptic, changed, actions);
                }

                // 2) 删除键统一手势（#1224）：
                // - 横向左拖超过 DELETE_STEP_PT 且 |dx| > |dy|（开着 flick_delete_word）：进入拖删，
                //   步数只由离按下点总位移算（DragLedger），左拖删词/字、右滑放回；
                // - 否则按方向扇形判划键：上划清空（flick_clear）、下滑删整行（flick_delete_line）、
                //   左划删一词（flick_delete_word），滑够阈值取消连删，滑回键面可取消。
                if matches!(slot.action, KeyAction::Backspace) {
                    let dx = event.x - *down_x;
                    let dy = event.y - *down_y;
                    let step = DELETE_STEP_PT * layout.scale;
                    let mut changed = false;

                    if !*delete_drag
                        && self.config.flick_delete_word
                        && dx.abs() > step
                        && dx.abs() > dy.abs()
                    {
                        *delete_drag = true;
                        delete_ledger.reset();
                        *flick_broken = true;
                        *flick_dir = FlickDir::None;
                        if self.backspace_repeat.is_some_and(|(id, _)| id == event.id) {
                            self.backspace_repeat = None;
                        }
                        actions.push(GestureAction::BeginDeleteDrag);
                        changed = true;
                    }

                    if *delete_drag {
                        let delta = delete_ledger.delta(DragLedger::steps_of(dx, step));
                        if delta != 0 {
                            haptic = true;
                            actions.push(GestureAction::MoveDeletePointer(delta));
                        }
                        return (haptic, changed, actions);
                    }

                    if !*flick_broken {
                        let dist = dx.hypot(dy);
                        let threshold = FLICK_UP_PT * layout.scale;
                        if dist >= TRACK_SLOP_PT * layout.scale {
                            let (cand_dir, along, side) = if dx.abs() > dy.abs() {
                                if dx < 0.0 && self.config.flick_delete_word {
                                    (FlickDir::Left, -dx, dy.abs())
                                } else {
                                    (FlickDir::None, 0.0, 0.0)
                                }
                            } else if dy > 0.0 {
                                if self.config.flick_delete_line {
                                    (FlickDir::Down, dy, dx.abs())
                                } else {
                                    (FlickDir::None, 0.0, 0.0)
                                }
                            } else if self.config.flick_clear {
                                (FlickDir::Up, -dy, dx.abs())
                            } else {
                                (FlickDir::None, 0.0, 0.0)
                            };
                            // 上划/下滑的斜率上限放宽到 1.6，兼容单手拇指斜着划
                            let slope =
                                if cand_dir == FlickDir::Up && !self.config.flick_delete_word {
                                    1.6
                                } else {
                                    FLICK_SLOPE
                                };
                            if cand_dir != FlickDir::None
                                && along >= threshold
                                && side <= along * slope
                            {
                                let dir_changed = *flick_dir != cand_dir;
                                *flick_dir = cand_dir;
                                if self.backspace_repeat.is_some_and(|(id, _)| id == event.id) {
                                    self.backspace_repeat = None;
                                }
                                return (false, dir_changed, actions);
                            } else if *flick_dir != FlickDir::None
                                && (cand_dir != *flick_dir
                                    || along < threshold * 0.7
                                    || side > along * (slope + 0.2))
                            {
                                *flick_dir = FlickDir::None;
                                return (false, true, actions);
                            }
                        } else if *flick_dir != FlickDir::None {
                            *flick_dir = FlickDir::None;
                            return (false, true, actions);
                        }
                    }
                    return (false, false, actions);
                }

                let is_nine_key_digit = matches!(
                    slot.action,
                    KeyAction::NineKeyDigit(_) | KeyAction::StrokeKey { .. }
                );
                let can_flick_up = match &slot.action {
                    KeyAction::SemicolonShift => true,
                    KeyAction::Letter { flick: Some(_), .. }
                    | KeyAction::PairKey { flick: Some(_), .. }
                    | KeyAction::NineKeyDigit(_)
                    | KeyAction::StrokeKey { .. } => self.config.flick_symbols,
                    _ => false,
                };
                let can_flick_down = !composing
                    && self.config.flick_down_edit
                    && matches!(
                        &slot.action,
                        KeyAction::Letter { ch, .. } if letter_down_edit_action(*ch).is_some()
                    );
                let flickable = can_flick_up || can_flick_down;
                if flickable && !*flick_broken {
                    let up = *down_y - event.y;
                    let down = -up;
                    let side = (event.x - *down_x).abs();
                    let dist = side.hypot(up);
                    let slope = if is_nine_key_digit {
                        NINE_KEY_FLICK_SLOPE
                    } else {
                        FLICK_SLOPE
                    };
                    let up_threshold = if is_nine_key_digit {
                        NINE_KEY_FLICK_UP_PT
                    } else {
                        FLICK_UP_PT
                    };
                    if dist >= TRACK_SLOP_PT * layout.scale {
                        if can_flick_up && up > 0.0 && side <= up * slope {
                            if self
                                .pending_long_press
                                .is_some_and(|(id, _)| id == event.id)
                            {
                                self.pending_long_press = None;
                            }
                            if up >= up_threshold * layout.scale {
                                let changed = *flick_dir != FlickDir::Up;
                                *flick_dir = FlickDir::Up;
                                return (false, changed, actions);
                            }
                        } else if can_flick_down && down > 0.0 && side <= down * slope {
                            if self
                                .pending_long_press
                                .is_some_and(|(id, _)| id == event.id)
                            {
                                self.pending_long_press = None;
                            }
                            let down_threshold = FLICK_UP_PT * layout.scale;
                            if down >= down_threshold {
                                let changed = *flick_dir != FlickDir::Down;
                                *flick_dir = FlickDir::Down;
                                return (false, changed, actions);
                            } else if *flick_dir == FlickDir::Down && down < down_threshold * 0.7 {
                                *flick_dir = FlickDir::None;
                                return (false, true, actions);
                            }
                        } else {
                            *flick_broken = true;
                            let was_flicked = *flick_dir != FlickDir::None;
                            *flick_dir = FlickDir::None;
                            if was_flicked {
                                return (false, true, actions);
                            }
                        }
                    } else if *flick_dir == FlickDir::Down {
                        *flick_dir = FlickDir::None;
                        return (false, true, actions);
                    }
                }

                // 3) 滑行输入进入判定（挪开 >= 0.6 键宽且未进入上滑态）
                if self.swipe_pointer == Some(event.id)
                    && *flick_dir == FlickDir::None
                    && let Some(first) = self.swipe_points.first()
                {
                    let dist = (event.x - first.x).hypot(event.y - first.y);
                    if dist >= self.swipe_threshold_px && (*flick_broken || !flickable) {
                        self.swipe_active = true;
                        *triggered = true;
                        if self
                            .pending_long_press
                            .is_some_and(|(id, _)| id == event.id)
                        {
                            self.pending_long_press = None;
                        }
                        return (false, true, actions);
                    }
                }

                // 按下键在 Down 时锁定，Move 不再滑换到相邻键，
                // 避免在「重输」或「回车」上滑经过删除键时误触发删除键的「清空」手势。
                let _ = triggered;
                (false, false, actions)
            }
            PointerTarget::Side { .. } => (false, false, actions),
        }
    }

    pub(in crate::gesture::tracker) fn clear_swipe(&mut self) {
        self.swipe_pointer = None;
        self.swipe_threshold_px = 0.0;
        self.swipe_active = false;
        self.swipe_points.clear();
    }

    pub(in crate::gesture::tracker) fn allows_swipe(&self, layout: &KeyboardLayout) -> bool {
        self.config.swipe_input
            && layout.language != InputLanguage::Japanese
            && !layout.mode.is_temporary()
            && (layout.language == InputLanguage::English || layout.mode == KeyboardMode::Qwerty)
    }
}
