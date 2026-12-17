//! 惯性滚动：抬手速度够快时接着滚，按定时逐帧衰减。

pub(in crate::keyboard) mod active;
pub(in crate::keyboard) mod target;

use crate::keyboard::MobileKeyboard;
use crate::keyboard::fling::active::ActiveFling;
use crate::keyboard::fling::target::FlingTarget;
use crate::panel::{
    ActivePanel, catalog_tabs_max_scroll, phrase_group_max_scroll, toolbar_buttons_for,
};

impl MobileKeyboard {
    pub(in crate::keyboard) fn fling_next_tick_ms(&self) -> Option<u64> {
        self.fling.map(|_| 16)
    }

    pub(in crate::keyboard) fn start_fling_if_fast(
        &mut self,
        target: FlingTarget,
        velocity_px_s: f32,
        last_ms: u64,
        up_ms: u64,
    ) {
        if up_ms.saturating_sub(last_ms) > 80 {
            return;
        }
        let scale = self.layout.scale;
        if velocity_px_s.abs() <= 160.0 * scale {
            return;
        }
        let max_v = 6000.0 * scale;
        self.fling = Some(ActiveFling {
            target,
            velocity_px_s: velocity_px_s.clamp(-max_v, max_v),
            last_ms: up_ms,
        });
    }

    pub(in crate::keyboard) fn step_fling(&mut self, now_ms: u64) -> bool {
        let Some(mut fling) = self.fling else {
            return false;
        };
        let dt_ms = now_ms.saturating_sub(fling.last_ms);
        if dt_ms == 0 {
            return false;
        }
        let dt_s = (dt_ms as f32 / 1000.0).clamp(0.001, 0.05);
        let delta = fling.velocity_px_s * dt_s;
        let moved = match fling.target {
            FlingTarget::CandidateStrip => self.gesture.scroll_candidate_by(delta),
            FlingTarget::Toolbar => {
                let (_, max_scroll) = toolbar_buttons_for(
                    &self.layout,
                    &self.toolbar_tools,
                    self.session.traditional(),
                    self.toolbar_scroll_px,
                );
                let next = (self.toolbar_scroll_px + delta).clamp(0.0, max_scroll);
                let changed = (next - self.toolbar_scroll_px).abs() >= 0.25;
                self.toolbar_scroll_px = next;
                changed
            }
            FlingTarget::SideColumn => {
                let (_, max_scroll) = self
                    .layout
                    .build_side_slots_scrolled(self.session.pinyin_choices(), self.side_scroll_px);
                let next = (self.side_scroll_px + delta).clamp(0.0, max_scroll);
                let changed = (next - self.side_scroll_px).abs() >= 0.25;
                self.side_scroll_px = next;
                changed
            }
            FlingTarget::CatalogTabs => {
                let max_tab = catalog_tabs_max_scroll(
                    &self.layout,
                    &self.panel,
                    self.surface.painter_mut(),
                    &self.palette,
                );
                if let ActivePanel::Catalog { tab_scroll, .. } = &mut self.panel {
                    let next = (*tab_scroll + delta).clamp(0.0, max_tab);
                    let changed = (next - *tab_scroll).abs() >= 0.25;
                    *tab_scroll = next;
                    changed
                } else {
                    false
                }
            }
            FlingTarget::PhraseGroups => {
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
                    let next = (*group_scroll_px + delta).clamp(0.0, max_g);
                    let changed = (next - *group_scroll_px).abs() >= 0.25;
                    *group_scroll_px = next;
                    changed
                } else {
                    false
                }
            }
            FlingTarget::PanelVertical => match &mut self.panel {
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
                    let next = (*scroll_y + delta).clamp(0.0, *max_scroll_y);
                    let changed = (next - *scroll_y).abs() >= 0.25;
                    *scroll_y = next;
                    changed
                }
                _ => false,
            },
        };
        let next_v = fling.velocity_px_s * (-4.8 * dt_s).exp();
        if !moved || next_v.abs() < 35.0 * self.layout.scale {
            self.fling = None;
        } else {
            fling.velocity_px_s = next_v;
            fling.last_ms = now_ms;
            self.fling = Some(fling);
        }
        moved
    }
}
