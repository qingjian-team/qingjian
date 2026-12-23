//! 定时推进：长按、连删与语音按住的计时。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::layout::{CandidateSlot, KeyAction, KeyboardLayout};

use crate::gesture::action::GestureAction;
use crate::gesture::pointer::{FlickDir, PointerTarget};

use crate::gesture::tracker::GestureTracker;
use crate::gesture::tracker::REPEAT_INTERVAL_MS;

impl GestureTracker {
    /// 下一次需要外部调用 `on_tick` 的间隔毫秒数。
    pub fn next_tick_ms(&self, now_ms: u64) -> Option<u64> {
        let mut earliest: Option<u64> = None;
        for item in [
            self.backspace_repeat,
            self.pending_long_press,
            self.pending_space_hold,
        ]
        .into_iter()
        .flatten()
        {
            let delay = item.1.saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        earliest
    }

    /// 处理一条触摸事件，返回 `(haptic, needs_render, actions)`。
    pub fn handle_touch(
        &mut self,
        event: TouchEvent,
        layout: &KeyboardLayout,
        candidates: &[CandidateSlot],
        pinyin_choices: &[String],
        composing: bool,
    ) -> (bool, bool, Vec<GestureAction>) {
        match event.phase {
            TouchPhase::Down => self.on_down(event, layout, candidates, pinyin_choices, composing),
            TouchPhase::Move => self.on_move(event, layout, composing),
            TouchPhase::Up => self.on_up(event, layout),
            TouchPhase::Cancel => self.on_cancel(event.id),
        }
    }

    /// 定时驱动长按连删与长按选择气泡，返回 `(haptic, needs_render, actions)`。
    pub fn on_tick(&mut self, now_ms: u64) -> (bool, bool, Vec<GestureAction>) {
        let mut haptic = false;
        let mut needs_render = false;
        let mut actions = Vec::new();

        if let Some((pointer_id, fire_at)) = self.backspace_repeat {
            if !self.pointers.contains_key(&pointer_id) {
                self.backspace_repeat = None;
            } else if now_ms >= fire_at {
                // 一旦开始连删，锁定本笔不再当划键（上划清空/下滑删整行），避免手指微漂误触发
                if let Some(PointerTarget::Key {
                    flick_broken,
                    flick_dir,
                    ..
                }) = self.pointers.get_mut(&pointer_id)
                {
                    *flick_broken = true;
                    *flick_dir = FlickDir::None;
                }
                self.backspace_repeat =
                    Some((pointer_id, now_ms.saturating_add(REPEAT_INTERVAL_MS)));
                haptic = true;
                needs_render = true;
                actions.push(GestureAction::Key {
                    action: KeyAction::Backspace,
                    flicked: false,
                    repeat: true,
                    touch_hint: None,
                });
            }
        }

        if let Some((pointer_id, fire_at)) = self.pending_long_press {
            if !self.pointers.contains_key(&pointer_id) {
                self.pending_long_press = None;
            } else if now_ms >= fire_at {
                self.pending_long_press = None;
                match self.pointers.get(&pointer_id).copied() {
                    Some(PointerTarget::Key {
                        key_id,
                        down_x,
                        down_y,
                        flick_dir: FlickDir::None,
                        cursor_mode: false,
                        delete_drag: false,
                        triggered: false,
                        ..
                    }) => {
                        if self.swipe_pointer == Some(pointer_id) {
                            self.clear_swipe();
                        }
                        haptic = true;
                        needs_render = true;
                        actions.push(GestureAction::LongPressKey {
                            pointer_id,
                            key_id,
                            down_x,
                            down_y,
                        });
                    }
                    Some(PointerTarget::Strip {
                        start_x,
                        down_candidate: Some(candidate_index),
                        dragged: false,
                        ..
                    }) => {
                        haptic = true;
                        needs_render = true;
                        actions.push(GestureAction::LongPressCandidate {
                            pointer_id,
                            candidate_index,
                            down_x: start_x,
                        });
                    }
                    _ => {}
                }
            }
        }

        if let Some((pointer_id, fire_at)) = self.pending_space_hold {
            if !self.pointers.contains_key(&pointer_id) {
                self.pending_space_hold = None;
            } else if now_ms >= fire_at {
                self.pending_space_hold = None;
                if let Some(PointerTarget::Key {
                    cursor_mode: false,
                    triggered: false,
                    ..
                }) = self.pointers.get(&pointer_id)
                {
                    haptic = true;
                    needs_render = true;
                    actions.push(GestureAction::SpaceHold { pointer_id });
                }
            }
        }

        (haptic, needs_render, actions)
    }
}
