//! 手指抬起与触摸取消：结算点按、划键与滑行。

use bamboo_slip::TouchEvent;
use qingjian_core::SwipePoint;

use crate::layout::{KeyAction, KeyboardLayout};

use crate::gesture::action::{GestureAction, letter_down_edit_action};
use crate::gesture::pointer::{FlickDir, PointerTarget};
use crate::gesture::spatial::compute_touch_hint;

use crate::gesture::tracker::GestureTracker;

impl GestureTracker {
    pub(in crate::gesture::tracker) fn on_up(
        &mut self,
        event: TouchEvent,
        layout: &KeyboardLayout,
    ) -> (bool, bool, Vec<GestureAction>) {
        if self.backspace_repeat.is_some_and(|(id, _)| id == event.id) {
            self.backspace_repeat = None;
        }
        if self
            .pending_long_press
            .is_some_and(|(id, _)| id == event.id)
        {
            self.pending_long_press = None;
        }
        if self
            .pending_space_hold
            .is_some_and(|(id, _)| id == event.id)
        {
            self.pending_space_hold = None;
        }

        let mut actions = Vec::new();
        if self.swipe_pointer == Some(event.id) {
            let was_swiping = self.swipe_active;
            let mut points = std::mem::take(&mut self.swipe_points);
            self.clear_swipe();
            if was_swiping {
                points.push(SwipePoint {
                    x: event.x,
                    y: event.y,
                });
                self.pointers.remove(&event.id);
                actions.push(GestureAction::Swipe(points));
                return (false, true, actions);
            }
        }

        let Some(target) = self.pointers.remove(&event.id) else {
            return (false, false, Vec::new());
        };
        match target {
            PointerTarget::Strip {
                down_candidate,
                dragged,
                last_ms,
                velocity_px_s,
                ..
            } => {
                self.highlighted_candidate = None;
                if !dragged {
                    if let Some(index) = down_candidate {
                        actions.push(GestureAction::SelectCandidate(index));
                    }
                } else if event.time_ms.saturating_sub(last_ms) <= 80
                    && velocity_px_s.abs() > 160.0 * layout.scale
                {
                    actions.push(GestureAction::CandidateFling {
                        velocity_px_s,
                        time_ms: event.time_ms,
                    });
                }
            }
            PointerTarget::Side { index } => {
                actions.push(GestureAction::TapSide(index));
            }
            PointerTarget::Key {
                key_id,
                down_x,
                down_y,
                flick_dir,
                cursor_mode,
                delete_drag,
                triggered,
                ..
            } => {
                if cursor_mode {
                    return (false, true, actions);
                }
                if delete_drag {
                    actions.push(GestureAction::EndDeleteDrag);
                    return (false, true, actions);
                }
                if let Some(slot) = layout.keys.get(key_id) {
                    if matches!(slot.action, KeyAction::Backspace) {
                        match flick_dir {
                            FlickDir::Up => actions.push(GestureAction::ClearBefore),
                            FlickDir::Down => actions.push(GestureAction::DeleteLine),
                            FlickDir::Left => actions.push(GestureAction::DeleteWord),
                            FlickDir::None => {}
                        }
                    } else if !triggered {
                        if flick_dir == FlickDir::Down
                            && let KeyAction::Letter { ch, .. } = &slot.action
                            && let Some(edit) = letter_down_edit_action(*ch)
                        {
                            actions.push(GestureAction::EditAction(edit));
                        } else {
                            let flicked = flick_dir == FlickDir::Up;
                            if flicked && matches!(slot.action, KeyAction::SemicolonShift) {
                                self.shift.tap(event.time_ms, &mut self.last_shift_ms);
                                actions.push(GestureAction::ShiftChanged);
                            } else {
                                actions.push(GestureAction::Key {
                                    action: slot.action.clone(),
                                    flicked,
                                    repeat: false,
                                    touch_hint: (!flicked)
                                        .then(|| compute_touch_hint(layout, key_id, down_x, down_y))
                                        .flatten(),
                                });
                            }
                        }
                    }
                }
            }
        }
        (false, true, actions)
    }

    pub(in crate::gesture::tracker) fn on_cancel(
        &mut self,
        pointer_id: u64,
    ) -> (bool, bool, Vec<GestureAction>) {
        if self
            .backspace_repeat
            .is_some_and(|(id, _)| id == pointer_id)
        {
            self.backspace_repeat = None;
        }
        if self
            .pending_long_press
            .is_some_and(|(id, _)| id == pointer_id)
        {
            self.pending_long_press = None;
        }
        if self
            .pending_space_hold
            .is_some_and(|(id, _)| id == pointer_id)
        {
            self.pending_space_hold = None;
        }
        let had_swipe = if self.swipe_pointer == Some(pointer_id) {
            let active = self.swipe_active;
            self.clear_swipe();
            active
        } else {
            false
        };
        let removed = self.pointers.remove(&pointer_id).is_some();
        if removed {
            self.highlighted_candidate = None;
        }
        (false, removed || had_swipe, Vec::new())
    }
}
