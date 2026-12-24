//! 九宫格 / 数字键盘左侧栏：独立滚动与点击。

pub(in crate::keyboard) mod drag;

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::gesture::TouchOutcome;
use crate::keyboard::MobileKeyboard;
use crate::keyboard::fling::target::FlingTarget;
use crate::keyboard::side::drag::SideDrag;
use crate::keyboard::update_scroll_velocity;

impl MobileKeyboard {
    /// 九宫格 / 数字键盘左侧栏独立滚动与点击。
    pub(in crate::keyboard) fn handle_side_touch(
        &mut self,
        event: TouchEvent,
    ) -> Option<TouchOutcome> {
        let (sx, sy, sw, sh) = self.layout.side_bounds?;
        let in_side = event.x >= sx && event.x <= sx + sw && event.y >= sy && event.y <= sy + sh;
        match event.phase {
            TouchPhase::Down if in_side => {
                self.side_drag = Some(SideDrag {
                    pointer_id: event.id,
                    last_y: event.y,
                    dragged: false,
                    last_ms: event.time_ms,
                    velocity_px_s: 0.0,
                });
                Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                })
            }
            TouchPhase::Move => {
                let mut drag = self.side_drag?;
                if drag.pointer_id != event.id {
                    return None;
                }
                let dy = drag.last_y - event.y;
                let slop = 8.0 * self.layout.scale;
                let mut needs_render = false;
                if drag.dragged || dy.abs() > slop {
                    drag.dragged = true;
                    update_scroll_velocity(
                        &mut drag.last_y,
                        &mut drag.last_ms,
                        &mut drag.velocity_px_s,
                        event.y,
                        event.time_ms,
                    );
                    let (_, max_scroll) = self.layout.build_side_slots_scrolled(
                        self.session.pinyin_choices(),
                        self.side_scroll_px,
                    );
                    let next = (self.side_scroll_px + dy).clamp(0.0, max_scroll);
                    if (next - self.side_scroll_px).abs() > 0.25 {
                        self.side_scroll_px = next;
                        needs_render = true;
                    }
                    drag.last_y = event.y;
                }
                self.side_drag = Some(drag);
                Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render,
                    commands: Vec::new(),
                    next_tick_ms: None,
                })
            }
            TouchPhase::Up => {
                let drag = self.side_drag?;
                if drag.pointer_id != event.id {
                    return None;
                }
                self.side_drag = None;
                let mut commands = Vec::new();
                let mut needs_render = false;
                let mut haptic = false;
                if drag.dragged {
                    self.start_fling_if_fast(
                        FlingTarget::SideColumn,
                        drag.velocity_px_s,
                        drag.last_ms,
                        event.time_ms,
                    );
                } else if let Some(slot) = self.layout.hit_side_scrolled(
                    event.x,
                    event.y,
                    self.session.pinyin_choices(),
                    self.side_scroll_px,
                ) {
                    haptic = true;
                    if slot.is_pinyin {
                        if self.mode == crate::layout::KeyboardMode::Stroke {
                            self.session.apply_stroke_radical(&slot.label);
                        } else {
                            self.session.pin_pinyin(&slot.label);
                        }
                    } else {
                        let text = self.session.side_symbol(&slot.label);
                        commands.extend(self.session.commit_symbol(&text));
                    }
                    self.gesture.reset_candidate_scroll();
                    self.candidates_dirty = true;
                    needs_render = true;
                }
                Some(TouchOutcome {
                    haptic,
                    haptic_hold: false,
                    needs_render,
                    commands,
                    next_tick_ms: None,
                })
            }
            TouchPhase::Cancel => {
                if self.side_drag.is_some_and(|d| d.pointer_id == event.id) {
                    self.side_drag = None;
                    return Some(TouchOutcome {
                        haptic: false,
                        haptic_hold: false,
                        needs_render: false,
                        commands: Vec::new(),
                        next_tick_ms: None,
                    });
                }
                None
            }
            _ => None,
        }
    }
}
