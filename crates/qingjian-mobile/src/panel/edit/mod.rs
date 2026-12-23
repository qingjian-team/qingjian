//! 文字编辑板：方向键、选择与复制粘贴宫格，绘制与命中。

pub(in crate::panel) mod geometry;

use crate::layout::KeyboardLayout;
use crate::panel::EditTile;
use crate::panel::chrome::{
    content_card_rect, draw_panel_header, draw_tile_plate, fitted_style, header_left_rect,
    stroke_round_rect, text_style,
};
use crate::panel::edit::geometry::EditPanelGeometry;
use crate::panel::hit::PanelHit;
use crate::panel::rect::PanelRect;
use crate::session::{CursorDirection, EditAction};
use crate::surface::icons::{PanelIcon, draw_panel_icon, fill_circle};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

pub(in crate::panel) fn edit_panel_geometry(layout: &KeyboardLayout) -> EditPanelGeometry {
    let scale = layout.scale;
    let body = content_card_rect(layout);
    let gap = 6.0 * scale;
    let col_w = (body.w + gap) / 4.0;
    let row_h = (body.h + gap) / 4.0;

    let cell = |col: usize, row: usize| PanelRect {
        x: body.x + col as f32 * col_w,
        y: body.y + row as f32 * row_h,
        w: (col_w - gap).max(1.0),
        h: (row_h - gap).max(1.0),
    };
    let pad = PanelRect {
        x: body.x,
        y: body.y,
        w: (col_w * 3.0 - gap).max(1.0),
        h: (row_h * 3.0 - gap).max(1.0),
    };
    let half_w = pad.w * 0.19;
    let half_h = (pad.h * 0.15).min(26.0 * scale);
    let select = PanelRect {
        x: pad.x + pad.w * 0.5 - half_w,
        y: pad.y + pad.h * 0.5 - half_h,
        w: half_w * 2.0,
        h: half_h * 2.0,
    };
    EditPanelGeometry {
        pad,
        select,
        delete: cell(3, 0),
        copy: cell(3, 1),
        cut: cell(3, 2),
        start: cell(0, 3),
        select_all: cell(1, 3),
        end: cell(2, 3),
        paste: cell(3, 3),
    }
}

/// 命中编辑板具体键位（用于按下/抬手高亮反馈）。
pub fn edit_panel_tile_at(
    layout: &KeyboardLayout,
    has_selection: bool,
    px: f32,
    py: f32,
) -> Option<EditTile> {
    if py < layout.strip_bottom_px() {
        return None;
    }
    let geom = edit_panel_geometry(layout);
    if geom.select.contains(px, py) {
        return Some(EditTile::Select);
    }
    if geom.pad.contains(px, py) {
        let dx = (px - (geom.pad.x + geom.pad.w * 0.5)) / geom.pad.w;
        let dy = (py - (geom.pad.y + geom.pad.h * 0.5)) / geom.pad.h;
        return Some(if dx.abs() > dy.abs() {
            if dx < 0.0 {
                EditTile::Left
            } else {
                EditTile::Right
            }
        } else if dy < 0.0 {
            EditTile::Up
        } else {
            EditTile::Down
        });
    }
    if geom.delete.contains(px, py) {
        return Some(EditTile::Delete);
    }
    if geom.copy.contains(px, py) {
        return has_selection.then_some(EditTile::Copy);
    }
    if geom.cut.contains(px, py) {
        return has_selection.then_some(EditTile::Cut);
    }
    if geom.start.contains(px, py) {
        return Some(EditTile::Start);
    }
    if geom.select_all.contains(px, py) {
        return Some(EditTile::SelectAll);
    }
    if geom.end.contains(px, py) {
        return Some(EditTile::End);
    }
    if geom.paste.contains(px, py) {
        return Some(EditTile::Paste);
    }
    None
}

pub(in crate::panel) fn draw_edit_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    selecting: bool,
    pressed: Option<EditTile>,
    has_selection: bool,
) {
    let scale = layout.scale;
    let radius = palette.key_radius_pt.max(8.0) * scale;

    // 浮起表头：返回 + 「文字编辑」
    draw_panel_header(
        canvas,
        painter,
        layout,
        palette,
        &["文字编辑"],
        0,
        PanelIcon::Back,
        None,
        None,
    );

    let geom = edit_panel_geometry(layout);

    // 左上 3×3 白色方向盘（带 1dp 底影）+ 4 个 30dp 空心矢量箭头（按压时绘制圆形高亮底）
    draw_tile_plate(canvas, geom.pad, radius, palette.key, scale, palette);
    let arrow_color = if selecting {
        palette.brand
    } else {
        palette.text
    };
    let cx = geom.pad.x + geom.pad.w * 0.5;
    let cy = geom.pad.y + geom.pad.h * 0.5;
    let arrow_x = geom.pad.w * 0.33;
    let arrow_y = geom.pad.h * 0.32;
    let arrow_r = (26.0 * scale).min(geom.pad.h * 0.14);
    for (tile, icon, ax, ay) in [
        (EditTile::Up, PanelIcon::Up, cx, cy - arrow_y),
        (EditTile::Down, PanelIcon::Down, cx, cy + arrow_y),
        (EditTile::Left, PanelIcon::Left, cx - arrow_x, cy),
        (EditTile::Right, PanelIcon::Right, cx + arrow_x, cy),
    ] {
        let is_pressed = pressed == Some(tile);
        if is_pressed {
            fill_circle(canvas, ax, ay, arrow_r, palette.pressed);
        }
        let icon_color = if is_pressed {
            palette.on_pressed
        } else {
            arrow_color
        };
        draw_panel_icon(canvas, icon, ax, ay, 30.0 * scale, icon_color);
    }

    // 中心「开始选择 / 取消选择」：未选描 1dp 边无底色（按压时填 pressed），选中填品牌色
    if selecting {
        canvas.fill_round_rect(
            geom.select.x,
            geom.select.y,
            geom.select.w,
            geom.select.h,
            8.0 * scale,
            palette.brand,
        );
    } else {
        if pressed == Some(EditTile::Select) {
            canvas.fill_round_rect(
                geom.select.x,
                geom.select.y,
                geom.select.w,
                geom.select.h,
                8.0 * scale,
                palette.pressed,
            );
        }
        stroke_round_rect(
            canvas,
            geom.select.x,
            geom.select.y,
            geom.select.w,
            geom.select.h,
            8.0 * scale,
            scale,
            palette.gloss,
        );
    }
    let sel_label = if selecting {
        "取消选择"
    } else {
        "开始选择"
    };
    let sel_style = fitted_style(
        painter,
        sel_label,
        15.0,
        (geom.select.w - 8.0 * scale).max(1.0),
        scale,
        FontWeight::REGULAR,
        if selecting {
            palette.on_brand
        } else if pressed == Some(EditTile::Select) {
            palette.on_pressed
        } else {
            palette.text
        },
        palette.text_gamma,
    );
    let ssz = painter.measure(sel_label, &sel_style);
    painter.draw(
        canvas,
        sel_label,
        &sel_style,
        geom.select.x + (geom.select.w - ssz.width) * 0.5,
        geom.select.y + (geom.select.h - ssz.height) * 0.5,
    );

    // 右列与底排操作格（矢量图标 + 文案横排/竖排自适应；按压高亮；无选区时复制/剪切置灰）
    let tiles = [
        (
            EditTile::Delete,
            geom.delete,
            PanelIcon::Backspace,
            "删除",
            true,
        ),
        (
            EditTile::Copy,
            geom.copy,
            PanelIcon::Copy,
            "复制",
            has_selection,
        ),
        (
            EditTile::Cut,
            geom.cut,
            PanelIcon::Cut,
            "剪切",
            has_selection,
        ),
        (EditTile::Start, geom.start, PanelIcon::ToStart, "", true),
        (
            EditTile::SelectAll,
            geom.select_all,
            PanelIcon::SelectAll,
            "全选",
            true,
        ),
        (EditTile::End, geom.end, PanelIcon::ToEnd, "", true),
        (EditTile::Paste, geom.paste, PanelIcon::Paste, "粘贴", true),
    ];
    for (tile, rect, icon, label, enabled) in tiles {
        let is_pressed = pressed == Some(tile) && enabled;
        let content_color = if is_pressed {
            palette.on_pressed
        } else if enabled {
            palette.text
        } else {
            palette.faint
        };
        let bg = if is_pressed {
            palette.pressed
        } else {
            palette.function_key
        };
        draw_tile_plate(canvas, rect, radius, bg, scale, palette);
        let tcx = rect.x + rect.w * 0.5;
        let tcy = rect.y + rect.h * 0.5;
        if label.is_empty() {
            draw_panel_icon(canvas, icon, tcx, tcy, 26.0 * scale, content_color);
            continue;
        }
        let lstyle = text_style(
            14.0,
            scale,
            FontWeight::REGULAR,
            content_color,
            palette.text_gamma,
        );
        let lsz = painter.measure(label, &lstyle);
        let icon_sz = 22.0 * scale;
        let spacing = 6.0 * scale;
        let total = icon_sz + spacing + lsz.width;
        if total > rect.w - 8.0 * scale {
            draw_panel_icon(
                canvas,
                icon,
                tcx,
                tcy - 10.0 * scale,
                icon_sz,
                content_color,
            );
            let small = fitted_style(
                painter,
                label,
                12.0,
                (rect.w - 4.0 * scale).max(1.0),
                scale,
                FontWeight::REGULAR,
                content_color,
                palette.text_gamma,
            );
            let ssz = painter.measure(label, &small);
            painter.draw(
                canvas,
                label,
                &small,
                tcx - ssz.width * 0.5,
                tcy + 14.0 * scale - ssz.height * 0.5,
            );
        } else {
            let left = tcx - total * 0.5;
            draw_panel_icon(
                canvas,
                icon,
                left + icon_sz * 0.5,
                tcy,
                icon_sz,
                content_color,
            );
            painter.draw(
                canvas,
                label,
                &lstyle,
                left + icon_sz + spacing,
                tcy - lsz.height * 0.5,
            );
        }
    }
}

pub(in crate::panel) fn hit_edit_panel(
    layout: &KeyboardLayout,
    selecting: bool,
    has_selection: bool,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    if header_left_rect(layout).contains(px, py) {
        return Some(PanelHit::Close);
    }
    let geom = edit_panel_geometry(layout);
    if geom.select.contains(px, py) {
        return Some(PanelHit::ToggleSelecting);
    }
    if geom.pad.contains(px, py) {
        let dx = (px - (geom.pad.x + geom.pad.w * 0.5)) / geom.pad.w;
        let dy = (py - (geom.pad.y + geom.pad.h * 0.5)) / geom.pad.h;
        let direction = if dx.abs() > dy.abs() {
            if dx < 0.0 {
                CursorDirection::Left
            } else {
                CursorDirection::Right
            }
        } else if dy < 0.0 {
            CursorDirection::Up
        } else {
            CursorDirection::Down
        };
        return Some(PanelHit::EditAction(EditAction::Move {
            direction,
            selecting,
        }));
    }
    if geom.delete.contains(px, py) {
        return Some(PanelHit::Backspace);
    }
    if geom.copy.contains(px, py) {
        return has_selection.then_some(PanelHit::EditAction(EditAction::Copy));
    }
    if geom.cut.contains(px, py) {
        return has_selection.then_some(PanelHit::EditAction(EditAction::Cut));
    }
    if geom.start.contains(px, py) {
        return Some(PanelHit::EditAction(EditAction::Move {
            direction: CursorDirection::Start,
            selecting,
        }));
    }
    if geom.select_all.contains(px, py) {
        return Some(PanelHit::EditAction(EditAction::SelectAll));
    }
    if geom.end.contains(px, py) {
        return Some(PanelHit::EditAction(EditAction::Move {
            direction: CursorDirection::End,
            selecting,
        }));
    }
    if geom.paste.contains(px, py) {
        return Some(PanelHit::EditAction(EditAction::Paste));
    }
    None
}
