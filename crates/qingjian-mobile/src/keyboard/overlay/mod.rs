//! 覆盖面板的开关与数据：打开、关闭、刷新面板内容，面板的定时与删键。

pub(in crate::keyboard) mod drag;
pub(in crate::keyboard) mod feedback;
mod hit;
pub(in crate::keyboard) mod repeat;
mod touch;

use crate::keyboard::MobileKeyboard;
use crate::panel::{
    ActivePanel, CatalogKind, ClipboardData, PanelHit, catalog_items, compute_panel_max_scroll,
};
use crate::session::{CursorDirection, EditAction, ShellCommand};

pub(in crate::keyboard) fn is_repeatable_panel_hit(hit: &PanelHit) -> bool {
    matches!(
        hit,
        PanelHit::Backspace
            | PanelHit::EditAction(EditAction::Move {
                direction: CursorDirection::Up
                    | CursorDirection::Down
                    | CursorDirection::Left
                    | CursorDirection::Right,
                ..
            })
    )
}

impl MobileKeyboard {
    /// 打开功能面板；`tab` 为 `Some(0|1)` 时同时更新记忆页签，为 `None` 时恢复上次页签。
    pub fn open_functions_panel(&mut self, tab: Option<usize>) {
        if let Some(t) = tab {
            self.last_function_tab = t.min(1);
        }
        self.set_panel(ActivePanel::functions(self.last_function_tab));
    }

    /// 显式打开或关闭覆盖面板。
    pub fn set_panel(&mut self, panel: ActivePanel) {
        self.fling = None;
        self.panel_drag = None;
        self.panel_repeat = None;
        self.emoji_long_press = None;
        self.grid_candidate_long_press = None;
        self.clip_image_long_press = None;
        self.clip_preview_pointer = None;
        self.pieces_long_press = None;
        if !matches!(panel, ActivePanel::Pieces { .. }) {
            self.pieces_preview.clear();
        }
        self.strip_button_pointer = None;
        self.preedit_drag = None;
        self.choice_popup = None;
        self.voice_hold_pointer = None;
        self.clear_delete_drag_state();
        self.gesture.cancel_all();
        if !matches!(panel, ActivePanel::CandidateGrid { .. }) {
            if self.session.reset_candidate_batch() {
                self.candidates_dirty = true;
            }
            self.session.reset_single_chars();
        }
        self.panel = panel;
        self.refresh_panel_data();
    }

    pub(in crate::keyboard) fn open_catalog_panel(&mut self, kind: CatalogKind) {
        let (category_idx, locked) = match kind {
            CatalogKind::Symbols => (self.last_symbol_category, self.catalog_locked),
            CatalogKind::Emoji => (self.last_emoji_category, false),
        };
        self.set_panel(ActivePanel::Catalog {
            kind,
            category_idx,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            locked,
            tab_scroll: 0.0,
            swipe_dx: 0.0,
            pressed_cell: None,
        });
    }

    /// 关闭当前覆盖面板回到软键盘；若此前确实有面板开着返回 true。
    pub fn close_panel(&mut self) -> bool {
        if self.panel.is_open() {
            self.set_panel(ActivePanel::None);
            true
        } else {
            false
        }
    }

    /// 当前是否有覆盖面板正打开。
    pub fn has_open_panel(&self) -> bool {
        self.panel.is_open()
    }

    /// 打开剪贴板或常用语面板（供全面屏底栏、浮层编辑返回等宿主入口调用，并记忆上次常用语分组）。
    pub fn open_clipboard_panel(&mut self, phrases_first: bool) {
        self.clipboard_cache = ClipboardData::load(self.session.user_dir(), self.clipboard_limit);
        let group_idx = self
            .clipboard_cache
            .groups
            .iter()
            .position(|g| g == &self.last_phrase_group)
            .unwrap_or(0);
        self.set_panel(ActivePanel::Clipboard {
            tab: usize::from(phrases_first),
            group_idx,
            group_scroll_px: 0.0,
            expanded: None,
            clear_armed: false,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            swipe_index: None,
            swipe_offset_px: 0.0,
        });
    }

    pub(in crate::keyboard) fn refresh_panel_data(&mut self) {
        if let ActivePanel::Catalog {
            kind, category_idx, ..
        } = self.panel
        {
            self.catalog_cache = catalog_items(
                kind,
                category_idx,
                self.session.user_dir(),
                &self.custom_common_symbols,
                self.pin_common_symbols,
            );
        } else {
            self.catalog_cache.clear();
        }
        if matches!(self.panel, ActivePanel::Clipboard { .. }) {
            self.clipboard_cache =
                ClipboardData::load(self.session.user_dir(), self.clipboard_limit);
            if let ActivePanel::Clipboard { group_idx, .. } = &mut self.panel {
                let max_g = self.clipboard_cache.groups.len().saturating_sub(1);
                *group_idx = (*group_idx).min(max_g);
            }
        }
        let max_scroll = compute_panel_max_scroll(
            &self.layout,
            &self.panel,
            self.session.candidates(),
            self.session.candidate_batch(),
            &self.catalog_cache,
            &self.clipboard_cache,
            self.surface.painter_mut(),
            &self.palette,
            self.layout_spec.text_scale(),
        );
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
                *max_scroll_y = max_scroll;
                *scroll_y = scroll_y.clamp(0.0, max_scroll);
            }
            ActivePanel::None
            | ActivePanel::LayoutPicker
            | ActivePanel::Edit { .. }
            | ActivePanel::Functions { .. }
            | ActivePanel::Voice { .. } => {}
        }
    }

    pub(in crate::keyboard) fn panel_next_tick_ms(&self, now_ms: u64) -> Option<u64> {
        let mut earliest: Option<u64> = None;
        if let Some(rep) = &self.panel_repeat
            && rep.active
        {
            let delay = rep.next_fire_ms.saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        if let Some((_, _, _, _, start_ms)) = &self.emoji_long_press {
            let delay = start_ms.saturating_add(350).saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        if let Some((_, _, _, _, start_ms)) = &self.grid_candidate_long_press {
            let delay = start_ms.saturating_add(350).saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        if let Some((_, _, _, _, start_ms)) = &self.clip_image_long_press {
            let delay = start_ms.saturating_add(350).saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        if let Some((_, _, _, _, start_ms)) = &self.pieces_long_press {
            let delay = start_ms.saturating_add(350).saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        earliest
    }

    pub(in crate::keyboard) fn apply_panel_backspace(
        &mut self,
        repeat: bool,
        commands: &mut Vec<ShellCommand>,
    ) {
        if let ActivePanel::Edit { selecting, .. } = &mut self.panel {
            *selecting = false;
        }
        if let Some(cmd) = self.session.backspace(repeat) {
            commands.push(cmd);
        }
        self.candidates_dirty = true;
        if matches!(self.panel, ActivePanel::CandidateGrid { .. }) && !self.session.is_composing() {
            self.close_panel();
        } else if matches!(self.panel, ActivePanel::CandidateGrid { .. }) {
            self.refresh_panel_data();
        }
    }

    pub(in crate::keyboard) fn sync_pieces_preview(&mut self) {
        self.pieces_preview = self.selected_pieces_text();
    }

    pub(in crate::keyboard) fn selected_pieces_text(&self) -> String {
        let ActivePanel::Pieces {
            pieces, selected, ..
        } = &self.panel
        else {
            return String::new();
        };
        let mut out = String::new();
        for (piece, &sel) in pieces.iter().zip(selected.iter()) {
            if sel {
                out.push_str(piece);
            }
        }
        out
    }
}
