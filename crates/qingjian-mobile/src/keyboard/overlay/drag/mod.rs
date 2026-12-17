//! 面板拖动：滚动、页签横滑、剪贴板左滑删除、拆词连选与测速。

pub(in crate::keyboard) mod state;

use bamboo_slip::TouchEvent;

use crate::keyboard::MobileKeyboard;
use crate::keyboard::overlay::drag::state::PanelDrag;
use crate::keyboard::overlay::feedback::PanelFeedback;
use crate::keyboard::update_scroll_velocity;
use crate::panel::{
    ActivePanel, catalog_step_category, catalog_tabs_max_scroll, nearest_piece_chip,
    phrase_group_max_scroll,
};

impl MobileKeyboard {
    /// 拖动中的面板：滚动、页签横滑、左滑删除、连选与惯性测速。返回 `true` 表示这次已经提前结束。
    pub(in crate::keyboard) fn panel_drag_move(
        &mut self,
        mut drag: PanelDrag,
        event: TouchEvent,
        slop: f32,
        fb: &mut PanelFeedback,
    ) -> bool {
        if drag.pointer_id == event.id {
            let dx = event.x - drag.start_x;
            let dy = event.y - drag.start_y;
            let bubble_slop = 10.0 * self.layout.scale;
            if dx.hypot(dy) > bubble_slop
                && let ActivePanel::Catalog { pressed_cell, .. } = &mut self.panel
                && pressed_cell.is_some()
            {
                *pressed_cell = None;
                fb.needs_render = true;
            }

            // 0) 符号/表情面板分类页签栏横/竖拖动
            if let Some(vertical) = drag.tab_scroll_axis {
                let axis_pos = if vertical { event.y } else { event.x };
                update_scroll_velocity(
                    &mut drag.last_axis_pos,
                    &mut drag.last_ms,
                    &mut drag.velocity_px_s,
                    axis_pos,
                    event.time_ms,
                );
                let delta = if vertical { dy } else { dx };
                if delta.abs() >= slop {
                    drag.dragged = true;
                }
                if drag.dragged {
                    let max_tab = catalog_tabs_max_scroll(
                        &self.layout,
                        &self.panel,
                        self.surface.painter_mut(),
                        &self.palette,
                    );
                    if let ActivePanel::Catalog { tab_scroll, .. } = &mut self.panel {
                        let next = (drag.start_scroll_y - delta).clamp(0.0, max_tab);
                        if (next - *tab_scroll).abs() >= 0.5 {
                            *tab_scroll = next;
                            fb.needs_render = true;
                        }
                    }
                }
                self.panel_drag = Some(drag);
                return true;
            }

            // 0.5) 常用语底部分组栏水平拖动滚动
            if drag.phrase_group_scroll {
                update_scroll_velocity(
                    &mut drag.last_axis_pos,
                    &mut drag.last_ms,
                    &mut drag.velocity_px_s,
                    event.x,
                    event.time_ms,
                );
                if dx.abs() >= slop {
                    drag.dragged = true;
                }
                if drag.dragged {
                    let max_g = phrase_group_max_scroll(
                        &self.layout,
                        &self.clipboard_cache.groups,
                        self.surface.painter_mut(),
                        &self.palette,
                    );
                    if let ActivePanel::Clipboard {
                        group_scroll_px, ..
                    } = &mut self.panel
                    {
                        let next = (drag.start_scroll_y - dx).clamp(0.0, max_g);
                        if (next - *group_scroll_px).abs() >= 0.5 {
                            *group_scroll_px = next;
                            fb.needs_render = true;
                        }
                    }
                }
                self.panel_drag = Some(drag);
                return true;
            }

            // 0.8) 符号/表情面板网格横滑切换相邻分类（可跨 Emoji ↔ 颜文字）
            if !drag.dragged
                && !drag.catalog_swiping
                && matches!(self.panel, ActivePanel::Catalog { .. })
                && dx.abs() > slop
                && dx.abs() > dy.abs()
            {
                drag.catalog_swiping = true;
                self.emoji_long_press = None;
                if let ActivePanel::Catalog { pressed_cell, .. } = &mut self.panel {
                    *pressed_cell = None;
                }
            }
            if drag.catalog_swiping {
                if let ActivePanel::Catalog {
                    kind,
                    category_idx,
                    swipe_dx,
                    ..
                } = &mut self.panel
                {
                    let step = if dx < 0.0 { 1 } else { -1 };
                    let has_next = catalog_step_category(*kind, *category_idx, step).is_some();
                    let next = if has_next { dx } else { dx / 3.0 };
                    if (next - *swipe_dx).abs() >= 0.5 {
                        *swipe_dx = next;
                        fb.needs_render = true;
                    }
                }
                self.panel_drag = Some(drag);
                return true;
            }

            // 1) 剪贴板页签左滑删除判定
            if !drag.dragged
                && !drag.swiping
                && drag.swipe_card.is_some()
                && dx < -slop
                && dx.abs() > dy.abs()
            {
                drag.swiping = true;
                if let ActivePanel::Clipboard { clear_armed, .. } = &mut self.panel {
                    *clear_armed = false;
                }
            }
            if drag.swiping {
                if let ActivePanel::Clipboard {
                    swipe_index,
                    swipe_offset_px,
                    ..
                } = &mut self.panel
                {
                    *swipe_index = drag.swipe_card;
                    let next = dx.clamp(-(self.layout.width_px as f32), 0.0);
                    if (next - *swipe_offset_px).abs() >= 1.0 {
                        *swipe_offset_px = next;
                        fb.needs_render = true;
                    }
                }
            } else {
                // 2) 拆词面板横向滑动连选判定
                if !drag.dragged
                    && !drag.sweeping
                    && let Some(start_idx) = drag.sweep_start
                    && dx.abs() > slop
                    && dx.abs() > dy.abs()
                    && let ActivePanel::Pieces { selected, .. } = &mut self.panel
                    && start_idx < selected.len()
                {
                    drag.sweeping = true;
                    drag.sweep_value = !selected[start_idx];
                    drag.sweep_base = selected.clone();
                    drag.sweep_end = Some(start_idx);
                    selected[start_idx] = drag.sweep_value;
                    self.sync_pieces_preview();
                    fb.haptic = true;
                    fb.needs_render = true;
                }
                if drag.sweeping {
                    let mut swept = false;
                    if let ActivePanel::Pieces {
                        pieces,
                        selected,
                        scroll_y,
                        ..
                    } = &mut self.panel
                        && let Some(start_idx) = drag.sweep_start
                        && let Some(cur_idx) = nearest_piece_chip(
                            &self.layout,
                            pieces,
                            *scroll_y,
                            self.surface.painter_mut(),
                            &self.palette,
                            event.x,
                            event.y,
                        )
                        && drag.sweep_end != Some(cur_idx)
                    {
                        drag.sweep_end = Some(cur_idx);
                        selected.clone_from(&drag.sweep_base);
                        let (lo, hi) = if start_idx <= cur_idx {
                            (start_idx, cur_idx)
                        } else {
                            (cur_idx, start_idx)
                        };
                        let end = hi.min(selected.len().saturating_sub(1));
                        for item in &mut selected[lo..=end] {
                            *item = drag.sweep_value;
                        }
                        swept = true;
                        fb.haptic = true;
                        fb.needs_render = true;
                    }
                    if swept {
                        self.sync_pieces_preview();
                    }
                } else {
                    // 3) 常规面板垂直滚动
                    update_scroll_velocity(
                        &mut drag.last_axis_pos,
                        &mut drag.last_ms,
                        &mut drag.velocity_px_s,
                        event.y,
                        event.time_ms,
                    );
                    if dy.abs() >= slop {
                        drag.dragged = true;
                        if let ActivePanel::Catalog { pressed_cell, .. } = &mut self.panel
                            && pressed_cell.is_some()
                        {
                            *pressed_cell = None;
                            fb.needs_render = true;
                        }
                    }
                    if drag.dragged {
                        match &mut self.panel {
                            ActivePanel::CandidateGrid {
                                scroll_y,
                                max_scroll_y,
                            }
                            | ActivePanel::Catalog {
                                scroll_y,
                                max_scroll_y,
                                ..
                            }
                            | ActivePanel::Toolbar {
                                scroll_y,
                                max_scroll_y,
                                ..
                            }
                            | ActivePanel::Clipboard {
                                scroll_y,
                                max_scroll_y,
                                ..
                            }
                            | ActivePanel::Pieces {
                                scroll_y,
                                max_scroll_y,
                                ..
                            } => {
                                let next = (drag.start_scroll_y - dy).clamp(0.0, *max_scroll_y);
                                if (next - *scroll_y).abs() >= 0.5 {
                                    *scroll_y = next;
                                    fb.needs_render = true;
                                }
                            }
                            ActivePanel::None
                            | ActivePanel::LayoutPicker
                            | ActivePanel::Edit { .. }
                            | ActivePanel::Functions { .. }
                            | ActivePanel::Voice { .. } => {}
                        }
                    }
                }
            }
        }
        self.panel_drag = Some(drag);
        false
    }
}
