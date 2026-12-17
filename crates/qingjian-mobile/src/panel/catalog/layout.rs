//! 符号与表情面板的排布：列数、行高、分类栏与格子的位置，页签滚动。

use crate::layout::KeyboardLayout;
use crate::panel::catalog::geometry::CatalogGeometry;
use crate::panel::catalog::geometry::catalog_geometry;
use crate::panel::chrome::{column_tab_rects, pill_tab_rects};
use crate::panel::rect::PanelRect;
use crate::panel::{ActivePanel, CatalogKind, catalog_category_names};
use crate::theme::MobilePalette;
use bamboo_slip::{DirtyRect, TextPainter};

/// 符号 / 表情面板底排高度与右下角功能键宽度（点）。
pub(in crate::panel) const CATALOG_BOTTOM_PT: f32 = 46.0;

pub(in crate::panel) const CATALOG_BOTTOM_KEY_PT: f32 = 56.0;

pub(in crate::panel) const CATALOG_SIDE_FRACTION: f32 = 6.2;

pub(in crate::panel) fn kaomoji_category_index() -> Option<usize> {
    catalog_category_names(CatalogKind::Emoji)
        .into_iter()
        .position(|name| name == "颜文字")
}

/// 返回当前面板底部/侧边展示的分类标签列表及其对应的真实 `category_idx`。
pub(in crate::panel) fn visible_catalog_categories(
    kind: CatalogKind,
    category_idx: usize,
) -> (Vec<&'static str>, Vec<usize>) {
    let all = catalog_category_names(kind);
    if kind == CatalogKind::Symbols {
        let indices = (0..all.len()).collect();
        return (all, indices);
    }
    let kaomoji_idx = all.iter().position(|&n| n == "颜文字");
    if let Some(ki) = kaomoji_idx
        && ki == category_idx
    {
        return (vec![all[ki]], vec![ki]);
    }
    let mut names = Vec::with_capacity(all.len());
    let mut indices = Vec::with_capacity(all.len());
    for (i, name) in all.into_iter().enumerate() {
        if name != "颜文字" {
            names.push(name);
            indices.push(i);
        }
    }
    (names, indices)
}

pub(in crate::panel) fn catalog_columns(
    kind: CatalogKind,
    category_idx: usize,
    items: &[String],
    grid_w: f32,
    scale: f32,
) -> usize {
    if kind == CatalogKind::Emoji {
        return if kaomoji_category_index() == Some(category_idx) {
            3
        } else {
            8
        };
    }
    let widest = items
        .iter()
        .map(|s| {
            s.chars()
                .map(|c| if (c as u32) < 0x80 { 6usize } else { 10 })
                .sum::<usize>()
        })
        .max()
        .unwrap_or(10);
    if widest <= 20 {
        if grid_w / 6.0 >= 44.0 * scale { 6 } else { 4 }
    } else if widest <= 50 {
        4
    } else {
        2
    }
}

pub(in crate::panel) fn catalog_row_height(
    kind: CatalogKind,
    cols: usize,
    grid: PanelRect,
    scale: f32,
) -> f32 {
    if kind == CatalogKind::Symbols {
        (grid.h / 4.0).max(32.0 * scale)
    } else if cols == 8 {
        (grid.w / 8.0).max(36.0 * scale)
    } else {
        52.0 * scale
    }
}

pub(in crate::panel) fn catalog_side_rects(side: PanelRect, left_column: bool) -> Vec<PanelRect> {
    let slots = if left_column { 2 } else { 3 };
    let h = (side.h / slots as f32).max(1.0);
    (0..slots)
        .map(|i| PanelRect {
            x: side.x,
            y: side.y + i as f32 * h,
            w: side.w,
            h,
        })
        .collect()
}

pub(in crate::panel) fn catalog_category_rects(
    painter: &mut TextPainter,
    geom: &CatalogGeometry,
    labels: &[&str],
    scroll_px: f32,
    scale: f32,
    palette: &MobilePalette,
) -> (Vec<PanelRect>, f32) {
    if geom.left_column {
        column_tab_rects(geom.bottom_tabs, labels.len(), scroll_px, scale)
    } else {
        pill_tab_rects(painter, geom.bottom_tabs, labels, scroll_px, scale, palette)
    }
}

pub(in crate::panel) fn catalog_grid_dirty_rect(
    geom: &CatalogGeometry,
    width_px: u32,
    height_px: u32,
) -> DirtyRect {
    let x0 = geom.grid.x.ceil().clamp(0.0, width_px as f32) as u32;
    let y0 = geom.grid.y.ceil().clamp(0.0, height_px as f32) as u32;
    let x1 = (geom.grid.x + geom.grid.w)
        .floor()
        .clamp(0.0, width_px as f32) as u32;
    let y1 = (geom.grid.y + geom.grid.h)
        .floor()
        .clamp(0.0, height_px as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        DirtyRect::empty()
    } else {
        DirtyRect {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
}

/// 返回相邻分类的真实 `category_idx`（`step = 1` 下一类，`-1` 上一类；表情可跨 Emoji ↔ 颜文字）。
pub fn catalog_step_category(kind: CatalogKind, category_idx: usize, step: isize) -> Option<usize> {
    let all = catalog_category_names(kind);
    let seq: Vec<usize> = if kind == CatalogKind::Symbols {
        (0..all.len()).collect()
    } else {
        let kaomoji = all.iter().position(|&n| n == "颜文字");
        let mut order: Vec<usize> = (0..all.len()).filter(|&i| Some(i) != kaomoji).collect();
        if let Some(ki) = kaomoji {
            order.push(ki);
        }
        order
    };
    let pos = seq.iter().position(|&i| i == category_idx)?;
    pos.checked_add_signed(step)
        .and_then(|n| seq.get(n).copied())
}

/// 返回符号/表情面板主网格区域宽度（像素，用于横滑切分类阈值计算）。
pub fn catalog_grid_width(layout: &KeyboardLayout, kind: CatalogKind) -> f32 {
    catalog_geometry(layout, kind).grid.w
}

/// 命中符号/表情面板网格中的具体一格，返回 `(条目文本, [x, y, w, h])`（视图坐标，用于按压放大气泡）。
#[allow(clippy::too_many_arguments)]
pub fn catalog_item_cell_at(
    layout: &KeyboardLayout,
    kind: CatalogKind,
    category_idx: usize,
    items: &[String],
    scroll_y: f32,
    px: f32,
    py: f32,
) -> Option<(String, [f32; 4])> {
    let geom = catalog_geometry(layout, kind);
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
    let item = items.get(idx)?.clone();
    let x = geom.grid.x + cell_w * col as f32;
    let y = geom.grid.y + row_h * row as f32 - scroll_y;
    Some((item, [x, y, cell_w, row_h]))
}

/// 判断点 `(px, py)` 是否落入目录面板（符号/表情）的分类页签栏，返回 `Some(is_vertical)`。
pub fn catalog_tabs_scroll_axis(
    layout: &KeyboardLayout,
    panel: &ActivePanel,
    px: f32,
    py: f32,
) -> Option<bool> {
    let ActivePanel::Catalog { kind, .. } = panel else {
        return None;
    };
    let geom = catalog_geometry(layout, *kind);
    geom.bottom_tabs
        .contains(px, py)
        .then_some(geom.left_column)
}

/// 计算目录面板分类页签栏的最大可滚动偏移（像素）。
pub fn catalog_tabs_max_scroll(
    layout: &KeyboardLayout,
    panel: &ActivePanel,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> f32 {
    let ActivePanel::Catalog {
        kind, category_idx, ..
    } = panel
    else {
        return 0.0;
    };
    let geom = catalog_geometry(layout, *kind);
    let (cat_names, _) = visible_catalog_categories(*kind, *category_idx);
    catalog_category_rects(painter, &geom, &cat_names, 0.0, layout.scale, palette).1
}
