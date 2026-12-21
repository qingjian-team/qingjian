//! 符号与表情面板的点按命中。

use crate::layout::KeyboardLayout;
use crate::panel::CatalogKind;
use crate::panel::catalog::geometry::catalog_geometry;
use crate::panel::catalog::layout::catalog_category_rects;
use crate::panel::catalog::layout::catalog_columns;
use crate::panel::catalog::layout::catalog_row_height;
use crate::panel::catalog::layout::catalog_side_rects;
use crate::panel::catalog::layout::kaomoji_category_index;
use crate::panel::catalog::layout::visible_catalog_categories;
use crate::panel::chrome::{header_left_rect, header_tab_rects};
use crate::panel::hit::PanelHit;
use crate::theme::MobilePalette;
use bamboo_slip::TextPainter;

#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn hit_catalog_panel(
    layout: &KeyboardLayout,
    kind: CatalogKind,
    category_idx: usize,
    items: &[String],
    scroll_y: f32,
    tab_scroll: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    let geom = catalog_geometry(layout, kind);

    if kind == CatalogKind::Emoji && py >= layout.strip_top_px() && py < layout.strip_bottom_px() {
        if header_left_rect(layout).contains(px, py) {
            return Some(PanelHit::Close);
        }
        let tabs = header_tab_rects(layout, 2, false);
        if tabs[0].contains(px, py) {
            return Some(PanelHit::SelectCategory(0));
        }
        if tabs[1].contains(px, py)
            && let Some(ki) = kaomoji_category_index()
        {
            return Some(PanelHit::SelectCategory(ki));
        }
        return None;
    }

    if let Some(back) = geom.column_back
        && back.contains(px, py)
    {
        return Some(PanelHit::Close);
    }

    if !geom.side_column && geom.bottom_key.contains(px, py) {
        return Some(if geom.symbols {
            PanelHit::Close
        } else {
            PanelHit::Backspace
        });
    }

    if geom.bottom_tabs.contains(px, py) {
        let (cat_names, cat_indices) = visible_catalog_categories(kind, category_idx);
        let (rects, _) = catalog_category_rects(
            painter,
            &geom,
            &cat_names,
            tab_scroll,
            layout.scale,
            palette,
        );
        for (rect, orig_idx) in rects.into_iter().zip(cat_indices) {
            if rect.contains(px, py) {
                return Some(PanelHit::SelectCategory(orig_idx));
            }
        }
        return None;
    }

    if geom.symbols && geom.side.contains(px, py) {
        let side_slots = catalog_side_rects(geom.side, geom.side_column);
        for (i, rect) in side_slots.into_iter().enumerate() {
            if rect.contains(px, py) {
                let logical = if geom.side_column { i + 1 } else { i };
                return Some(match logical {
                    0 => PanelHit::Close,
                    1 => PanelHit::Backspace,
                    _ => PanelHit::ToggleCatalogLock,
                });
            }
        }
    }

    if !geom.grid.contains(px, py) {
        return None;
    }
    let scale = layout.scale;
    let cols = catalog_columns(kind, category_idx, items, geom.grid.w, scale);
    let cell_w = geom.grid.w / cols as f32;
    let row_h = catalog_row_height(kind, cols, geom.grid, scale);
    let col = ((px - geom.grid.x) / cell_w).floor() as isize;
    let row = ((py - geom.grid.y + scroll_y) / row_h).floor() as isize;
    if col < 0 || row < 0 || col as usize >= cols {
        return None;
    }
    let idx = row as usize * cols + col as usize;
    items.get(idx).cloned().map(PanelHit::CommitItem)
}
