//! 覆盖面板上的触摸：按住说话、按下、移动、抬起与取消。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::gesture::TouchOutcome;
use crate::keyboard::MobileKeyboard;
use crate::keyboard::fling::target::FlingTarget;
use crate::keyboard::overlay::drag::state::PanelDrag;
use crate::keyboard::overlay::feedback::PanelFeedback;
use crate::keyboard::overlay::is_repeatable_panel_hit;
use crate::keyboard::overlay::repeat::PanelRepeat;
use crate::panel::{
    ActivePanel, CatalogKind, PanelHit, VoiceTarget, catalog_grid_width, catalog_item_cell_at,
    catalog_step_category, catalog_tabs_scroll_axis, clipboard_card_at, edit_panel_tile_at,
    hit_test_panel, panel_body_contains, phrase_group_bar_rect, piece_chip_at, remove_clip_entry,
    voice_target_at,
};
use crate::session::ShellCommand;

impl MobileKeyboard {
    pub(in crate::keyboard) fn handle_panel_touch(&mut self, event: TouchEvent) -> TouchOutcome {
        let mut fb = PanelFeedback::default();
        let slop = 6.0 * self.layout.scale;
        if self.voice_hold_touch(event, &mut fb) {
            return fb.into_outcome(None);
        }
        let finished = match event.phase {
            TouchPhase::Down => {
                self.panel_touch_down(event, &mut fb);
                false
            }
            TouchPhase::Move => self.panel_touch_move(event, slop, &mut fb),
            TouchPhase::Up => {
                self.panel_touch_up(event, &mut fb);
                false
            }
            TouchPhase::Cancel => {
                self.panel_touch_cancel(event, &mut fb);
                false
            }
        };
        if !finished && self.candidates_dirty {
            self.ensure_candidate_slots();
        }
        let next_tick_ms = self.panel_next_tick_ms(event.time_ms);
        fb.into_outcome(next_tick_ms)
    }

    /// 按着空格说话时的触摸：移动更新拖选区（撤回 / 动作），松手立即结算。返回是否由它处理了这次触摸。
    pub(in crate::keyboard) fn voice_hold_touch(
        &mut self,
        event: TouchEvent,
        fb: &mut PanelFeedback,
    ) -> bool {
        // 按着空格说话中：任意移动更新拖选区（撤回 / 动作），松手立即结算
        if let ActivePanel::Voice {
            holding: true,
            target,
            ..
        } = &mut self.panel
        {
            match event.phase {
                TouchPhase::Move => {
                    let next = voice_target_at(&self.layout, event.x, event.y);
                    if next != *target {
                        *target = next;
                        fb.haptic = next != VoiceTarget::None;
                        fb.needs_render = true;
                    }
                }
                TouchPhase::Up | TouchPhase::Cancel => {
                    let final_target = *target;
                    let cancelled =
                        event.phase == TouchPhase::Cancel || final_target == VoiceTarget::Cancel;
                    if let ActivePanel::Voice {
                        holding,
                        recognizing,
                        ..
                    } = &mut self.panel
                    {
                        *holding = false;
                        *recognizing = !cancelled;
                    }
                    if cancelled {
                        fb.commands.push(ShellCommand::VoiceCancel);
                    } else {
                        fb.commands.push(ShellCommand::VoiceFinish {
                            act: final_target == VoiceTarget::Action,
                            hide: false,
                        });
                    }
                    fb.needs_render = true;
                }
                TouchPhase::Down => {}
            }
            return true;
        }
        false
    }

    /// 面板上手指按下。
    pub(in crate::keyboard) fn panel_touch_down(
        &mut self,
        event: TouchEvent,
        fb: &mut PanelFeedback,
    ) {
        // 编辑板按下高亮（方向键、开始选择及全部功能格）
        if let ActivePanel::Edit { pressed, .. } = &mut self.panel {
            let next = edit_panel_tile_at(&self.layout, self.has_selection, event.x, event.y);
            if *pressed != next {
                *pressed = next;
                fb.needs_render = true;
            }
        }
        // 编辑板方向键/删键、符号与表情面板删键、候选展开删键：按下即触发一次并启动 400ms / 50ms 连发
        if matches!(
            self.panel,
            ActivePanel::Edit { .. }
                | ActivePanel::Catalog { .. }
                | ActivePanel::CandidateGrid { .. }
        ) && let Some(hit) = hit_test_panel(
            &self.layout,
            &self.panel,
            self.session.candidates(),
            self.session.candidate_batch(),
            &self.catalog_cache,
            &self.clipboard_cache,
            self.surface.painter_mut(),
            &self.palette,
            self.has_selection,
            self.quick_toggles.game_keyboard.is_some(),
            self.layout_spec.text_scale(),
            event.x,
            event.y,
        ) && is_repeatable_panel_hit(&hit)
        {
            self.panel_drag = None;
            self.emoji_long_press = None;
            self.grid_candidate_long_press = None;
            if matches!(hit, PanelHit::Backspace) {
                self.apply_panel_backspace(false, &mut fb.commands);
            } else {
                self.apply_panel_hit(hit.clone(), &mut fb.commands);
            }
            fb.haptic = true;
            fb.needs_render = true;
            if self.panel.is_open() {
                self.panel_repeat = Some(PanelRepeat {
                    pointer_id: event.id,
                    hit,
                    down_x: event.x,
                    down_y: event.y,
                    next_fire_ms: event.time_ms.saturating_add(400),
                    active: true,
                });
            }
        } else if let Some(vertical) =
            catalog_tabs_scroll_axis(&self.layout, &self.panel, event.x, event.y)
        {
            let start_scroll = match self.panel {
                ActivePanel::Catalog { tab_scroll, .. } => tab_scroll,
                _ => 0.0,
            };
            self.panel_drag = Some(PanelDrag {
                pointer_id: event.id,
                start_x: event.x,
                start_y: event.y,
                start_scroll_y: start_scroll,
                dragged: false,
                swipe_card: None,
                swiping: false,
                sweep_start: None,
                sweep_end: None,
                sweep_value: true,
                sweep_base: Vec::new(),
                sweeping: false,
                tab_scroll_axis: Some(vertical),
                phrase_group_scroll: false,
                catalog_swiping: false,
                last_axis_pos: if vertical { event.y } else { event.x },
                last_ms: event.time_ms,
                velocity_px_s: 0.0,
            });
        } else if let ActivePanel::Clipboard {
            tab: 1,
            group_scroll_px,
            ..
        } = self.panel
            && phrase_group_bar_rect(&self.layout).contains(event.x, event.y)
        {
            self.panel_drag = Some(PanelDrag {
                pointer_id: event.id,
                start_x: event.x,
                start_y: event.y,
                start_scroll_y: group_scroll_px,
                dragged: false,
                swipe_card: None,
                swiping: false,
                sweep_start: None,
                sweep_end: None,
                sweep_value: true,
                sweep_base: Vec::new(),
                sweeping: false,
                tab_scroll_axis: None,
                phrase_group_scroll: true,
                catalog_swiping: false,
                last_axis_pos: event.x,
                last_ms: event.time_ms,
                velocity_px_s: 0.0,
            });
        } else if panel_body_contains(&self.layout, &self.panel, event.x, event.y) {
            let start_scroll_y = match self.panel {
                ActivePanel::CandidateGrid { scroll_y, .. }
                | ActivePanel::Catalog { scroll_y, .. }
                | ActivePanel::Toolbar { scroll_y, .. }
                | ActivePanel::Clipboard { scroll_y, .. }
                | ActivePanel::Pieces { scroll_y, .. } => scroll_y,
                ActivePanel::None
                | ActivePanel::LayoutPicker
                | ActivePanel::Edit { .. }
                | ActivePanel::Functions { .. }
                | ActivePanel::Voice { .. } => 0.0,
            };
            let swipe_card = match self.panel {
                ActivePanel::Clipboard {
                    tab: 0,
                    expanded,
                    scroll_y,
                    ..
                } => clipboard_card_at(
                    &self.layout,
                    &self.clipboard_cache,
                    expanded,
                    scroll_y,
                    event.x,
                    event.y,
                ),
                _ => None,
            };
            let sweep_start = match &self.panel {
                ActivePanel::Pieces {
                    pieces, scroll_y, ..
                } => piece_chip_at(
                    &self.layout,
                    pieces,
                    *scroll_y,
                    self.surface.painter_mut(),
                    &self.palette,
                    event.x,
                    event.y,
                ),
                _ => None,
            };
            self.pieces_long_press =
                sweep_start.map(|idx| (event.id, idx, event.x, event.y, event.time_ms));
            self.panel_drag = Some(PanelDrag {
                pointer_id: event.id,
                start_x: event.x,
                start_y: event.y,
                start_scroll_y,
                dragged: false,
                swipe_card,
                swiping: false,
                sweep_start,
                sweep_end: None,
                sweep_value: true,
                sweep_base: Vec::new(),
                sweeping: false,
                tab_scroll_axis: None,
                phrase_group_scroll: false,
                catalog_swiping: false,
                last_axis_pos: event.y,
                last_ms: event.time_ms,
                velocity_px_s: 0.0,
            });
            // 符号/表情面板按下具体一格时展示放大预览气泡
            if let ActivePanel::Catalog {
                kind,
                category_idx,
                scroll_y,
                pressed_cell,
                ..
            } = &mut self.panel
            {
                let hit_cell = catalog_item_cell_at(
                    &self.layout,
                    *kind,
                    *category_idx,
                    &self.catalog_cache,
                    *scroll_y,
                    event.x,
                    event.y,
                );
                if *pressed_cell != hit_cell {
                    *pressed_cell = hit_cell;
                    fb.needs_render = true;
                }
            }
            // 表情面板按下某个支持肤色的 emoji 时预约长按肤色气泡
            if matches!(
                self.panel,
                ActivePanel::Catalog {
                    kind: CatalogKind::Emoji,
                    ..
                }
            ) && let Some(PanelHit::CommitItem(emoji)) = hit_test_panel(
                &self.layout,
                &self.panel,
                self.session.candidates(),
                self.session.candidate_batch(),
                &self.catalog_cache,
                &self.clipboard_cache,
                self.surface.painter_mut(),
                &self.palette,
                self.has_selection,
                self.quick_toggles.game_keyboard.is_some(),
                self.layout_spec.text_scale(),
                event.x,
                event.y,
            ) && !qingjian_core::skin_tone_variants(&emoji).is_empty()
            {
                self.emoji_long_press = Some((event.id, emoji, event.x, event.y, event.time_ms));
            } else {
                self.emoji_long_press = None;
            }
            // 剪贴板图片卡片按下时预约长按全屏预览（仅命中图片本身，不含展开箭头或操作条）
            if matches!(self.panel, ActivePanel::Clipboard { tab: 0, .. })
                && let Some(PanelHit::ClipCommitImage(path)) = hit_test_panel(
                    &self.layout,
                    &self.panel,
                    self.session.candidates(),
                    self.session.candidate_batch(),
                    &self.catalog_cache,
                    &self.clipboard_cache,
                    self.surface.painter_mut(),
                    &self.palette,
                    self.has_selection,
                    self.quick_toggles.game_keyboard.is_some(),
                    self.layout_spec.text_scale(),
                    event.x,
                    event.y,
                )
            {
                self.clip_image_long_press =
                    Some((event.id, path, event.x, event.y, event.time_ms));
            } else {
                self.clip_image_long_press = None;
            }
            // 候选展开网格按下候选格时预约长按菜单（译词 / 删除 / 降权，issue #1018）
            if matches!(self.panel, ActivePanel::CandidateGrid { .. })
                && let Some(PanelHit::SelectCandidate(index)) = hit_test_panel(
                    &self.layout,
                    &self.panel,
                    self.session.candidates(),
                    self.session.candidate_batch(),
                    &self.catalog_cache,
                    &self.clipboard_cache,
                    self.surface.painter_mut(),
                    &self.palette,
                    self.has_selection,
                    self.quick_toggles.game_keyboard.is_some(),
                    self.layout_spec.text_scale(),
                    event.x,
                    event.y,
                )
                && (!self.session.candidate_senses(index).is_empty()
                    || self.session.candidate_forgettable(index))
            {
                self.grid_candidate_long_press =
                    Some((event.id, index, event.x, event.y, event.time_ms));
            } else {
                self.grid_candidate_long_press = None;
            }
        }
    }

    /// 面板上手指移动。返回 `true` 表示这次已经提前结束，不再刷新候选槽。
    pub(in crate::keyboard) fn panel_touch_move(
        &mut self,
        event: TouchEvent,
        slop: f32,
        fb: &mut PanelFeedback,
    ) -> bool {
        if let ActivePanel::Edit { pressed, .. } = &mut self.panel {
            let next = edit_panel_tile_at(&self.layout, self.has_selection, event.x, event.y);
            if *pressed != next {
                *pressed = next;
                fb.needs_render = true;
            }
        }
        if let Some((pid, _, dx0, dy0, _)) = &self.clip_image_long_press
            && *pid == event.id
            && ((event.x - dx0).abs() >= slop || (event.y - dy0).abs() >= slop)
        {
            self.clip_image_long_press = None;
        }
        if let Some((pid, _, dx0, dy0, _)) = self.pieces_long_press
            && pid == event.id
            && ((event.x - dx0).abs() >= slop || (event.y - dy0).abs() >= slop)
        {
            self.pieces_long_press = None;
        }
        if let Some(rep) = &mut self.panel_repeat
            && rep.pointer_id == event.id
        {
            if rep.active
                && (event.x - rep.down_x).hypot(event.y - rep.down_y) >= 24.0 * self.layout.scale
            {
                rep.active = false;
            }
            fb.haptic = false;
            return true;
        }
        if let Some((pid, _, dx0, dy0, _)) = &self.emoji_long_press
            && *pid == event.id
            && ((event.x - dx0).abs() >= slop || (event.y - dy0).abs() >= slop)
        {
            self.emoji_long_press = None;
        }
        if let Some((pid, _, dx0, dy0, _)) = self.grid_candidate_long_press
            && pid == event.id
            && ((event.x - dx0).abs() >= slop || (event.y - dy0).abs() >= slop)
        {
            self.grid_candidate_long_press = None;
        }
        if let Some(drag) = self.panel_drag.take() {
            return self.panel_drag_move(drag, event, slop, fb);
        }
        false
    }

    /// 面板上手指抬起。
    pub(in crate::keyboard) fn panel_touch_up(
        &mut self,
        event: TouchEvent,
        fb: &mut PanelFeedback,
    ) {
        self.emoji_long_press = None;
        self.grid_candidate_long_press = None;
        self.clip_image_long_press = None;
        self.pieces_long_press = None;
        if let ActivePanel::Edit { pressed, .. } = &mut self.panel
            && pressed.is_some()
        {
            *pressed = None;
            fb.needs_render = true;
        }
        if let ActivePanel::Catalog { pressed_cell, .. } = &mut self.panel
            && pressed_cell.is_some()
        {
            *pressed_cell = None;
            fb.needs_render = true;
        }
        let was_preview = self.clip_preview_pointer == Some(event.id);
        if was_preview {
            self.clip_preview_pointer = None;
        }
        let was_repeat = self
            .panel_repeat
            .as_ref()
            .is_some_and(|r| r.pointer_id == event.id);
        if was_repeat {
            self.panel_repeat = None;
        }
        let drag = self.panel_drag.take();
        let was_catalog_swiping = drag
            .as_ref()
            .is_some_and(|d| d.pointer_id == event.id && d.catalog_swiping);
        let was_swiping = drag
            .as_ref()
            .is_some_and(|d| d.pointer_id == event.id && d.swiping);
        let was_sweeping = drag
            .as_ref()
            .is_some_and(|d| d.pointer_id == event.id && d.sweeping);
        let was_dragged = drag
            .as_ref()
            .is_some_and(|d| d.pointer_id == event.id && d.dragged);

        if was_repeat || was_preview {
            // 可连发键已在 Down 触发，长按预览已在 on_tick 触发，抬手均不再重复触发
        } else if was_catalog_swiping {
            let mut switched_to: Option<(CatalogKind, usize)> = None;
            if let ActivePanel::Catalog {
                kind,
                category_idx,
                scroll_y,
                swipe_dx,
                ..
            } = &mut self.panel
            {
                let dx = *swipe_dx;
                *swipe_dx = 0.0;
                let grid_w = catalog_grid_width(&self.layout, *kind);
                if dx.abs() > grid_w / 5.0 {
                    let step = if dx < 0.0 { 1 } else { -1 };
                    if let Some(next_idx) = catalog_step_category(*kind, *category_idx, step) {
                        *category_idx = next_idx;
                        *scroll_y = 0.0;
                        switched_to = Some((*kind, next_idx));
                    }
                }
            }
            if let Some((kind, next_idx)) = switched_to {
                match kind {
                    CatalogKind::Symbols => self.last_symbol_category = next_idx,
                    CatalogKind::Emoji => self.last_emoji_category = next_idx,
                }
                self.refresh_panel_data();
            }
            fb.needs_render = true;
        } else if was_swiping {
            let threshold = -(self.layout.width_px as f32) * 0.35;
            let mut delete_idx = None;
            if let ActivePanel::Clipboard {
                swipe_index,
                swipe_offset_px,
                expanded,
                ..
            } = &mut self.panel
            {
                if *swipe_offset_px <= threshold {
                    delete_idx = *swipe_index;
                    *expanded = None;
                }
                *swipe_index = None;
                *swipe_offset_px = 0.0;
            }
            if let Some(idx) = delete_idx
                && remove_clip_entry(self.session.user_dir(), idx)
            {
                fb.haptic = true;
                fb.commands.push(ShellCommand::ClipboardChanged);
                self.refresh_panel_data();
            }
            fb.needs_render = true;
        } else if was_dragged
            && !was_sweeping
            && let Some(drag_info) = drag.as_ref().filter(|d| d.pointer_id == event.id)
        {
            let target = if drag_info.tab_scroll_axis.is_some() {
                FlingTarget::CatalogTabs
            } else if drag_info.phrase_group_scroll {
                FlingTarget::PhraseGroups
            } else {
                FlingTarget::PanelVertical
            };
            self.start_fling_if_fast(
                target,
                drag_info.velocity_px_s,
                drag_info.last_ms,
                event.time_ms,
            );
        } else if !was_dragged && !was_sweeping {
            let hit = hit_test_panel(
                &self.layout,
                &self.panel,
                self.session.candidates(),
                self.session.candidate_batch(),
                &self.catalog_cache,
                &self.clipboard_cache,
                self.surface.painter_mut(),
                &self.palette,
                self.has_selection,
                self.quick_toggles.game_keyboard.is_some(),
                self.layout_spec.text_scale(),
                event.x,
                event.y,
            );
            if !matches!(hit, Some(PanelHit::ClipboardClearTap))
                && let ActivePanel::Clipboard { clear_armed, .. } = &mut self.panel
                && *clear_armed
            {
                *clear_armed = false;
                fb.needs_render = true;
            }
            if let Some(hit) = hit {
                fb.haptic = true;
                fb.needs_render = true;
                self.apply_panel_hit(hit, &mut fb.commands);
            }
        }
    }

    /// 面板上的触摸被系统取消。
    pub(in crate::keyboard) fn panel_touch_cancel(
        &mut self,
        event: TouchEvent,
        fb: &mut PanelFeedback,
    ) {
        self.emoji_long_press = None;
        self.grid_candidate_long_press = None;
        self.clip_image_long_press = None;
        self.pieces_long_press = None;
        if let ActivePanel::Edit { pressed, .. } = &mut self.panel
            && pressed.is_some()
        {
            *pressed = None;
            fb.needs_render = true;
        }
        if let ActivePanel::Catalog {
            swipe_dx,
            pressed_cell,
            ..
        } = &mut self.panel
            && (*swipe_dx != 0.0 || pressed_cell.is_some())
        {
            *swipe_dx = 0.0;
            *pressed_cell = None;
            fb.needs_render = true;
        }
        if self.clip_preview_pointer == Some(event.id) {
            self.clip_preview_pointer = None;
        }
        if self
            .panel_repeat
            .as_ref()
            .is_some_and(|r| r.pointer_id == event.id)
        {
            self.panel_repeat = None;
        }
        self.panel_drag = None;
        if let ActivePanel::Clipboard {
            swipe_index,
            swipe_offset_px,
            ..
        } = &mut self.panel
            && swipe_index.is_some()
        {
            *swipe_index = None;
            *swipe_offset_px = 0.0;
            fb.needs_render = true;
        }
    }
}
