//! 触摸与定时入口：按触点分发到候选条、侧栏、面板与键区，定时推进长按、连删与惯性滚动。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::gesture::{ActiveChoicePopup, ChoiceItem, ChoiceKind, GestureAction, TouchOutcome};
use crate::keyboard::MobileKeyboard;
use crate::keyboard::min_tick;
use crate::panel::{ActivePanel, PanelHit};
use crate::surface::measure_choice_widths;

impl MobileKeyboard {
    /// 收到触摸事件：立即返回触觉标志、待执行系统命令、是否需要重画与下次定时器间隔。
    pub fn on_touch(&mut self, event: TouchEvent) -> TouchOutcome {
        if event.phase == TouchPhase::Down {
            self.fling = None;
        }
        let dismissed = self.dismiss_strip_overlay_on_down(event);
        let mut outcome = if let Some(outcome) = self.handle_overlay_touch(event) {
            outcome
        } else if let Some(outcome) = self.handle_choice_popup_touch(event) {
            outcome
        } else if let Some(outcome) = self.handle_top_bar_touch(event) {
            outcome
        } else if self.panel.is_open() {
            self.handle_panel_touch(event)
        } else if let Some(outcome) = self.handle_strip_action_touch(event) {
            outcome
        } else if let Some(outcome) = self.handle_side_touch(event) {
            outcome
        } else {
            self.ensure_candidate_slots();
            let (haptic, mut needs_render, actions) = self.gesture.handle_touch(
                event,
                &self.layout,
                &self.candidate_slots,
                self.session.pinyin_choices(),
                self.session.is_composing(),
            );
            if event.phase == TouchPhase::Down && self.layout.in_strip(event.y) {
                self.strip_press_candidate = self.gesture.highlighted_candidate().and_then(|idx| {
                    self.session
                        .candidates()
                        .get(idx)
                        .map(|c| (event.id, idx, c.word.clone()))
                });
            }
            if matches!(event.phase, TouchPhase::Up | TouchPhase::Cancel)
                && self.voice_hold_pointer == Some(event.id)
            {
                self.voice_hold_pointer = None;
            }
            let mut commands = Vec::new();
            let mut haptic_hold = false;
            for action in actions {
                let (changed, hold) = self.apply_action(action, &mut commands);
                needs_render |= changed;
                haptic_hold |= hold;
            }
            if matches!(event.phase, TouchPhase::Up | TouchPhase::Cancel)
                && self
                    .strip_press_candidate
                    .as_ref()
                    .is_some_and(|(id, _, _)| *id == event.id)
            {
                self.strip_press_candidate = None;
            }
            if self.candidates_dirty {
                self.ensure_candidate_slots();
            }
            TouchOutcome {
                haptic: haptic || haptic_hold,
                haptic_hold,
                needs_render,
                commands,
                next_tick_ms: min_tick(
                    self.gesture.next_tick_ms(event.time_ms),
                    self.fling_next_tick_ms(),
                ),
            }
        };
        if self.top_bar.is_open() {
            let intercepted = self.intercept_top_bar_commands(&mut outcome.commands, event.time_ms);
            outcome.needs_render |= intercepted;
        }
        outcome.needs_render |= dismissed;
        outcome.needs_render |= self.reconcile_overlay_commands(&outcome.commands, event.time_ms);
        outcome.next_tick_ms = min_tick(
            outcome.next_tick_ms,
            min_tick(
                self.fling_next_tick_ms(),
                min_tick(
                    self.top_bar_next_tick_ms(event.time_ms),
                    self.overlays_next_tick_ms(event.time_ms),
                ),
            ),
        );
        if !self.quick_toggles.haptic {
            outcome.haptic = false;
            outcome.haptic_hold = false;
        }
        outcome
    }

    /// 定时回调（驱动退格长按连删、编辑板/符号面板连发、长按选择气泡、Emoji 肤色气泡、快捷翻译防抖与共享浮层）。
    pub fn on_tick(&mut self, now_ms: u64) -> TouchOutcome {
        let overlay_changed = self.tick_overlays(now_ms);
        let mut outcome = self.tick_keyboard(now_ms);
        outcome.needs_render |= overlay_changed;
        outcome.needs_render |= self.reconcile_overlay_commands(&outcome.commands, now_ms);
        outcome.next_tick_ms = min_tick(outcome.next_tick_ms, self.overlays_next_tick_ms(now_ms));
        outcome
    }

    /// 键盘下一次需要定时回调的最短间隔。宿主同一时刻只留一个定时器，浮层在触摸之外要预约时也得把长按、连删等算进来。
    pub(in crate::keyboard) fn pending_tick_ms(&self, now_ms: u64) -> Option<u64> {
        [
            self.gesture.next_tick_ms(now_ms),
            self.panel_next_tick_ms(now_ms),
            self.fling_next_tick_ms(),
            self.top_bar_next_tick_ms(now_ms),
            self.overlays_next_tick_ms(now_ms),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// 浮层以外的定时推进；浮层的重绘与预约由 [`Self::on_tick`] 统一并入，这里任何分支提前返回都不影响浮层动画。
    fn tick_keyboard(&mut self, now_ms: u64) -> TouchOutcome {
        if let Some(outcome) = self.tick_top_bar(now_ms) {
            return outcome;
        }
        if let Some(rep) = &mut self.panel_repeat
            && rep.active
            && now_ms >= rep.next_fire_ms
        {
            rep.next_fire_ms = now_ms.saturating_add(50);
            let hit = rep.hit.clone();
            let mut commands = Vec::new();
            if matches!(hit, PanelHit::Backspace) {
                self.apply_panel_backspace(true, &mut commands);
            } else {
                self.apply_panel_hit(hit, &mut commands);
            }
            if self.candidates_dirty {
                self.ensure_candidate_slots();
            }
            if self.top_bar.is_open() {
                let _ = self.intercept_top_bar_commands(&mut commands, now_ms);
            }
            return TouchOutcome {
                haptic: self.quick_toggles.haptic,
                haptic_hold: false,
                needs_render: true,
                commands,
                next_tick_ms: min_tick(
                    self.panel_next_tick_ms(now_ms),
                    self.top_bar_next_tick_ms(now_ms),
                ),
            };
        }
        if let Some((pid, emoji, dx, dy, start_ms)) = self.emoji_long_press.clone()
            && now_ms.saturating_sub(start_ms) >= 340
        {
            self.emoji_long_press = None;
            let tones = qingjian_core::skin_tone_variants(&emoji);
            if !tones.is_empty() {
                let mut items = Vec::with_capacity(tones.len() + 1);
                items.push(ChoiceItem {
                    title: emoji,
                    note: String::new(),
                    fresh: false,
                });
                for tone in tones {
                    items.push(ChoiceItem {
                        title: tone,
                        note: String::new(),
                        fresh: false,
                    });
                }
                let scale = self.layout.scale;
                let widths =
                    measure_choice_widths(self.surface.painter_mut(), &items, &self.palette, scale);
                self.panel_drag = None;
                if let ActivePanel::Catalog { pressed_cell, .. } = &mut self.panel {
                    *pressed_cell = None;
                }
                self.choice_popup = ActiveChoicePopup::build_horizontal(
                    pid,
                    ChoiceKind::CatalogItem { is_symbol: false },
                    items,
                    Some(0),
                    &widths,
                    dx,
                    dy,
                    (dy - 24.0 * scale).max(0.0),
                    false,
                    self.native_choice_popup,
                    true,
                    false,
                    self.layout.height_px as f32 + 40.0 * scale,
                    self.layout.width_px as f32,
                    self.layout.height_px as f32,
                    scale,
                );
                return TouchOutcome {
                    haptic: self.quick_toggles.haptic,
                    haptic_hold: self.quick_toggles.haptic,
                    needs_render: true,
                    commands: Vec::new(),
                    next_tick_ms: None,
                };
            }
        }
        if let Some((pid, index, dx, dy, start_ms)) = self.grid_candidate_long_press
            && now_ms.saturating_sub(start_ms) >= 340
        {
            self.grid_candidate_long_press = None;
            self.panel_drag = None;
            if self.open_grid_candidate_choice_popup(pid, index, dx, dy) {
                return TouchOutcome {
                    haptic: self.quick_toggles.haptic,
                    haptic_hold: self.quick_toggles.haptic,
                    needs_render: true,
                    commands: Vec::new(),
                    next_tick_ms: None,
                };
            }
        }
        if let Some((pid, path, _, _, start_ms)) = self.clip_image_long_press.clone()
            && now_ms.saturating_sub(start_ms) >= 340
        {
            self.clip_image_long_press = None;
            self.panel_drag = None;
            self.clip_preview_pointer = Some(pid);
            let opened = self.open_image_preview(&path);
            return TouchOutcome {
                haptic: self.quick_toggles.haptic,
                haptic_hold: self.quick_toggles.haptic,
                needs_render: opened,
                commands: Vec::new(),
                next_tick_ms: None,
            };
        }
        if let Some((pid, chip_idx, _, _, start_ms)) = self.pieces_long_press
            && now_ms.saturating_sub(start_ms) >= 340
        {
            self.pieces_long_press = None;
            if let Some(drag) = &mut self.panel_drag
                && drag.pointer_id == pid
                && !drag.dragged
                && !drag.sweeping
                && let ActivePanel::Pieces { selected, .. } = &mut self.panel
                && chip_idx < selected.len()
            {
                drag.sweeping = true;
                drag.sweep_start = Some(chip_idx);
                drag.sweep_value = !selected[chip_idx];
                drag.sweep_base = selected.clone();
                drag.sweep_end = Some(chip_idx);
                selected[chip_idx] = drag.sweep_value;
                self.sync_pieces_preview();
                return TouchOutcome {
                    haptic: self.quick_toggles.haptic,
                    haptic_hold: self.quick_toggles.haptic,
                    needs_render: true,
                    commands: Vec::new(),
                    next_tick_ms: None,
                };
            }
        }
        let fling_moved = self.step_fling(now_ms);
        let (haptic, mut needs_render, actions) = self.gesture.on_tick(now_ms);
        needs_render |= fling_moved;
        let mut commands = Vec::new();
        let mut haptic_hold = false;
        let mut suppressed_tap = false;
        for action in actions {
            let is_hold_action = matches!(
                action,
                GestureAction::LongPressKey { .. }
                    | GestureAction::LongPressCandidate { .. }
                    | GestureAction::SpaceHold { .. }
            );
            let (changed, hold) = self.apply_action(action, &mut commands);
            needs_render |= changed;
            haptic_hold |= hold;
            if is_hold_action {
                suppressed_tap = true;
            }
        }
        if self.candidates_dirty {
            self.ensure_candidate_slots();
        }
        if self.top_bar.is_open() {
            let intercepted = self.intercept_top_bar_commands(&mut commands, now_ms);
            needs_render |= intercepted;
        }
        let next_tick_ms = min_tick(
            min_tick(
                self.gesture.next_tick_ms(now_ms),
                self.panel_next_tick_ms(now_ms),
            ),
            min_tick(self.fling_next_tick_ms(), self.top_bar_next_tick_ms(now_ms)),
        );
        TouchOutcome {
            haptic: ((haptic && !suppressed_tap) || haptic_hold) && self.quick_toggles.haptic,
            haptic_hold: haptic_hold && self.quick_toggles.haptic,
            needs_render,
            commands,
            next_tick_ms,
        }
    }
}
