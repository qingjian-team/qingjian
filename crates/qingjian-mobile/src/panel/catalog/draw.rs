//! 符号与表情面板的绘制与滚动。

use crate::layout::KeyboardLayout;
use crate::panel::CatalogKind;
use crate::panel::catalog::geometry::CatalogGeometry;
use crate::panel::catalog::geometry::catalog_geometry;
use crate::panel::catalog::layout::catalog_columns;
use crate::panel::catalog::layout::catalog_grid_dirty_rect;
use crate::panel::catalog::layout::catalog_row_height;
use crate::panel::catalog::layout::catalog_side_rects;
use crate::panel::catalog::layout::kaomoji_category_index;
use crate::panel::catalog::layout::visible_catalog_categories;
use crate::panel::chrome::{
    draw_column_tabs, draw_panel_header, draw_pill_tabs, fitted_style, text_style,
};
use crate::surface::icons::{KeyIcon, PanelIcon, draw_key_icon, draw_panel_icon};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, DirtyRect, FontWeight, TextPainter};

#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn draw_catalog_grid_cells(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    geom: &CatalogGeometry,
    clip: DirtyRect,
    scale: f32,
    palette: &MobilePalette,
    kind: CatalogKind,
    category_idx: usize,
    items: &[String],
    scroll_px: f32,
    swipe_dx: f32,
) -> f32 {
    let div = (0.7 * scale).max(1.0);
    let cols = catalog_columns(kind, category_idx, items, geom.grid.w, scale);
    let cell_w = geom.grid.w / cols as f32;
    let row_h = catalog_row_height(kind, cols, geom.grid, scale);
    let font_pt = if kind == CatalogKind::Emoji && cols == 8 {
        // iOS Apple Color Emoji 的 sbix 档位为 20/32/48/64/96/160px；超过 64px 会跳到 96/160px 档，
        // 实机 --emoji-spike 证实 200 个 Emoji 在 64px 仅占 4.0 MB、81px 暴涨至 13.6 MB（3.4 倍），
        // 因此 iOS 上封顶 64px 原生档（3x 下 21.3pt），兼顾 Retina 清晰度与扩展内存红线。
        if cfg!(target_os = "ios") {
            (64.0 / scale).min(27.0)
        } else {
            27.0
        }
    } else if cols >= 5 {
        22.0
    } else {
        16.0
    };
    let rows = items.len().div_ceil(cols);
    if clip.is_empty() {
        return (rows as f32 * row_h - geom.grid.h).max(0.0);
    }

    let clip_top = clip.y as f32;
    let clip_bottom = clip.bottom() as f32;
    // 向上下各留少许余量，保证跨露出条带边界的字形完整绘制并被 clip 精确裁剪
    let margin = 4.0 * scale;
    let first_row =
        (((clip_top - margin - geom.grid.y + scroll_px) / row_h).floor() as isize).max(0) as usize;
    let last_row = (((clip_bottom + margin - geom.grid.y + scroll_px) / row_h).ceil() as isize)
        .clamp(0, rows as isize) as usize;

    canvas.push_clip(
        clip.x as f32,
        clip.y as f32,
        clip.width as f32,
        clip.height as f32,
        0.0,
    );
    let max_cell_w = (cell_w - 8.0 * scale).max(1.0);
    let base_style = text_style(
        font_pt,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    for row in first_row..last_row {
        let y = geom.grid.y + row as f32 * row_h - scroll_px;
        for col in 0..cols {
            let Some(item) = items.get(row * cols + col) else {
                break;
            };
            let base_sz = painter.measure(item, &base_style);
            let (style, sz) = if base_sz.width <= max_cell_w {
                (base_style, base_sz)
            } else {
                let s = fitted_style(
                    painter,
                    item,
                    font_pt,
                    max_cell_w,
                    scale,
                    FontWeight::REGULAR,
                    palette.text,
                    palette.text_gamma,
                );
                let m = painter.measure(item, &s);
                (s, m)
            };
            let cx = geom.grid.x + swipe_dx + cell_w * (col as f32 + 0.5);
            painter.draw(
                canvas,
                item,
                &style,
                cx - sz.width * 0.5,
                (y + (row_h - sz.height) * 0.5).round(),
            );
        }
        if geom.symbols {
            canvas.fill_rect(
                geom.grid.x + swipe_dx,
                (y + row_h - div).round(),
                geom.grid.w,
                div,
                palette.faint,
            );
        }
    }
    if geom.symbols {
        for col in 1..cols {
            let x = geom.grid.x + swipe_dx + cell_w * col as f32;
            canvas.fill_rect(x, clip_top, div, clip.height as f32, palette.faint);
        }
    }
    canvas.pop_clip();

    (rows as f32 * row_h - geom.grid.h).max(0.0)
}

/// 符号/表情面板纯垂直滚动快路径：平移既有网格像素，仅重画新露出的条带，返回需要上传的网格脏矩形。
#[allow(clippy::too_many_arguments)]
pub fn scroll_catalog_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    kind: CatalogKind,
    category_idx: usize,
    items: &[String],
    old_scroll_px: i32,
    new_scroll_px: i32,
) -> DirtyRect {
    let delta_y = new_scroll_px - old_scroll_px;
    if delta_y == 0 {
        return DirtyRect::empty();
    }
    let geom = catalog_geometry(layout, kind);
    let grid_dirty = catalog_grid_dirty_rect(&geom, layout.width_px, layout.height_px);
    if grid_dirty.is_empty() {
        return DirtyRect::empty();
    }
    let exposed = canvas.scroll_rect_vertical(grid_dirty, delta_y);
    if exposed.is_empty() {
        return DirtyRect::empty();
    }
    canvas.fill_rect(
        exposed.x as f32,
        exposed.y as f32,
        exposed.width as f32,
        exposed.height as f32,
        palette.board,
    );
    let _ = draw_catalog_grid_cells(
        canvas,
        painter,
        &geom,
        exposed,
        layout.scale,
        palette,
        kind,
        category_idx,
        items,
        new_scroll_px as f32,
        0.0,
    );
    grid_dirty
}

#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn draw_catalog_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    kind: CatalogKind,
    category_idx: usize,
    locked: bool,
    tab_scroll: f32,
    swipe_dx: f32,
    pressed_cell: Option<(&str, [f32; 4])>,
    items: &[String],
    scroll_y: f32,
) -> f32 {
    let scale = layout.scale;
    let div = (0.7 * scale).max(1.0);
    let geom = catalog_geometry(layout, kind);

    // 1) 表情面板顶部浮起圆角表头（Emoji / 颜文字）；符号面板无表头
    if kind == CatalogKind::Emoji {
        let on_kaomoji = kaomoji_category_index() == Some(category_idx);
        draw_panel_header(
            canvas,
            painter,
            layout,
            palette,
            &["Emoji", "颜文字"],
            usize::from(on_kaomoji),
            PanelIcon::Back,
            None,
            None,
        );
    }

    // 2) 中间网格（符号带细线分格；表情无网格线）
    let grid_clip = catalog_grid_dirty_rect(&geom, layout.width_px, layout.height_px);
    let max_scroll = draw_catalog_grid_cells(
        canvas,
        painter,
        &geom,
        grid_clip,
        scale,
        palette,
        kind,
        category_idx,
        items,
        scroll_y.round(),
        swipe_dx,
    );

    // 3) 符号面板右列（返回 / 矢量删除 / 锁定开关）
    if geom.symbols {
        canvas.fill_rect(
            geom.side.x,
            geom.side.y,
            geom.side.w,
            geom.side.h,
            palette.function_key,
        );
        let side_slots = catalog_side_rects(geom.side, geom.side_column);
        let first = usize::from(!geom.side_column);
        if !geom.side_column {
            let r = side_slots[0];
            let style = text_style(
                16.0,
                scale,
                FontWeight::REGULAR,
                palette.text,
                palette.text_gamma,
            );
            let sz = painter.measure("返回", &style);
            painter.draw(
                canvas,
                "返回",
                &style,
                r.x + (r.w - sz.width) * 0.5,
                r.y + (r.h - sz.height) * 0.5,
            );
        }
        let del_r = side_slots[first];
        draw_key_icon(
            canvas,
            KeyIcon::Backspace,
            del_r.x + del_r.w * 0.5,
            del_r.y + del_r.h * 0.5,
            24.0 * scale,
            palette.text,
        );
        let lock_r = side_slots[first + 1];
        draw_panel_icon(
            canvas,
            if locked {
                PanelIcon::Lock
            } else {
                PanelIcon::Unlock
            },
            lock_r.x + lock_r.w * 0.5,
            lock_r.y + lock_r.h * 0.5,
            24.0 * scale,
            if locked { palette.brand } else { palette.text },
        );
        for rect in &side_slots[1..] {
            canvas.fill_rect(rect.x, rect.y, rect.w, div, palette.faint);
        }
    }

    // 4) 分类栏与底栏/左栏
    let (cat_names, cat_indices) = visible_catalog_categories(kind, category_idx);
    let selected_vis = cat_indices
        .iter()
        .position(|&idx| idx == category_idx)
        .unwrap_or(0);
    if geom.side_column {
        canvas.fill_rect(
            geom.bottom_tabs.x,
            geom.bottom_tabs.y,
            geom.bottom_tabs.w,
            layout.height_px as f32,
            palette.function_key,
        );
        draw_column_tabs(
            canvas,
            painter,
            geom.bottom_tabs,
            &cat_names,
            selected_vis,
            tab_scroll,
            scale,
            palette,
        );
        if let Some(back) = geom.column_back {
            canvas.fill_rect(
                back.x + 12.0 * scale,
                back.y,
                (back.w - 24.0 * scale).max(1.0),
                div,
                palette.faint,
            );
            let style = text_style(
                16.0,
                scale,
                FontWeight::REGULAR,
                palette.text,
                palette.text_gamma,
            );
            let sz = painter.measure("返回", &style);
            painter.draw(
                canvas,
                "返回",
                &style,
                back.x + (back.w - sz.width) * 0.5,
                back.y + (back.h - sz.height) * 0.5,
            );
        }
    } else {
        canvas.fill_rect(
            0.0,
            geom.bottom_tabs.y,
            layout.width_px as f32,
            geom.bottom_tabs.h,
            palette.function_key,
        );
        draw_pill_tabs(
            canvas,
            painter,
            geom.bottom_tabs,
            &cat_names,
            selected_vis,
            tab_scroll,
            scale,
            palette,
        );
        canvas.fill_rect(
            geom.bottom_key.x,
            geom.bottom_key.y + 12.0 * scale,
            div,
            (geom.bottom_key.h - 24.0 * scale).max(1.0),
            palette.faint,
        );
        let kcx = geom.bottom_key.x + geom.bottom_key.w * 0.5;
        let kcy = geom.bottom_key.y + geom.bottom_key.h * 0.5;
        if geom.symbols {
            draw_panel_icon(
                canvas,
                PanelIcon::Keyboard,
                kcx,
                kcy,
                24.0 * scale,
                palette.text,
            );
        } else {
            draw_key_icon(
                canvas,
                KeyIcon::Backspace,
                kcx,
                kcy,
                24.0 * scale,
                palette.text,
            );
        }
    }

    // 5) 手指按住格子上方放大气泡
    if let Some((item, [cx0, cy0, cw, ch])) = pressed_cell {
        let grow = cw * 0.15;
        let bh = ch * 1.15;
        let bottom = (cy0 - 2.0 * scale).max(bh);
        let bx = (cx0 - grow).max(0.0);
        let br = (cx0 + cw + grow).min(layout.width_px as f32);
        let by = (bottom - bh).max(0.0);
        let bw = (br - bx).max(1.0);
        let radius = 12.0 * scale;
        canvas.fill_round_rect(bx, by + scale, bw, bh, radius, palette.shadow);
        canvas.fill_round_rect(bx, by, bw, bh, radius, palette.key);
        let pt = if geom.symbols {
            26.0
        } else if cfg!(target_os = "ios") {
            (64.0 / scale).min(27.0)
        } else {
            36.0
        };
        let bstyle = fitted_style(
            painter,
            item,
            pt,
            (bw - 8.0 * scale).max(1.0),
            scale,
            FontWeight::REGULAR,
            palette.text,
            palette.text_gamma,
        );
        let bsz = painter.measure(item, &bstyle);
        painter.draw(
            canvas,
            item,
            &bstyle,
            bx + (bw - bsz.width) * 0.5,
            by + (bh - bsz.height) * 0.5,
        );
    }

    max_scroll
}
