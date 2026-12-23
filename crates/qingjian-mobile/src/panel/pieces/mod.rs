//! 拆词面板：把一段文字拆成词块，点选、滑动连选、复制与上屏。

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::panel::chrome::{draw_panel_header, header_left_rect, text_style};
use crate::panel::hit::PanelHit;
use crate::panel::rect::PanelRect;
use crate::surface::icons::{KeyIcon, PanelIcon, draw_key_icon};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

/// 拆词芯片高度（逻辑点）。
pub(in crate::panel) const PIECE_CHIP_PT: f32 = 34.0;

/// 拆词底栏高度（逻辑点）。
pub(in crate::panel) const PIECES_BAR_PT: f32 = 44.0;

/// 绘制拆词（滑动连选）面板，并返回最大滚动偏移。
pub fn draw_pieces_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    pieces: &[String],
    selected: &[bool],
    scroll_y: f32,
) -> f32 {
    let scale = layout.scale;
    // 浮起圆角表头：返回 + 「滑动选词」
    draw_panel_header(
        canvas,
        painter,
        layout,
        palette,
        &["滑动选词"],
        0,
        PanelIcon::Back,
        None,
        None,
    );

    let area = pieces_area_rect(layout);
    let (chips, total_h) = layout_piece_chips(pieces, layout, painter, palette);
    canvas.push_clip(area.x, area.y, area.w, area.h, 0.0);
    let radius = 8.0 * scale;
    for (i, (piece, rect)) in pieces.iter().zip(chips.iter()).enumerate() {
        let top = area.y + rect.y - scroll_y;
        if top + rect.h < area.y || top > area.y + area.h {
            continue;
        }
        let is_sel = selected.get(i).copied().unwrap_or(false);
        let bg = if is_sel { palette.pressed } else { palette.key };
        let is_blank = piece.chars().all(char::is_whitespace);
        let fg = if is_sel {
            palette.on_pressed
        } else if is_blank {
            palette.gloss
        } else {
            palette.text
        };
        canvas.fill_round_rect(rect.x, top, rect.w, rect.h, radius, bg);
        if piece == "\n" || piece == "\r\n" || piece == "\r" {
            draw_key_icon(
                canvas,
                KeyIcon::Enter,
                rect.x + rect.w * 0.5,
                top + rect.h * 0.5,
                16.0 * scale,
                fg,
            );
            continue;
        }
        let label = piece_display_label(piece);
        let cstyle = text_style(
            if is_blank { 14.0 } else { 16.0 },
            scale,
            if is_sel {
                FontWeight(600)
            } else {
                FontWeight::REGULAR
            },
            fg,
            palette.text_gamma,
        );
        let csz = painter.measure(&label, &cstyle);
        painter.draw(
            canvas,
            &label,
            &cstyle,
            rect.x + (rect.w - csz.width) * 0.5,
            top + (rect.h - csz.height) * 0.5,
        );
    }
    canvas.pop_clip();

    // 底部按钮：全选 | 复制 | 完成（12dp 圆角）
    let [all_r, copy_r, done_r] = pieces_bottom_rects(layout);
    let all_selected = !selected.is_empty() && selected.iter().all(|&s| s);
    for (rect, label, primary) in [
        (
            all_r,
            if all_selected {
                "取消全选"
            } else {
                "全选"
            },
            false,
        ),
        (copy_r, "复制", false),
        (done_r, "完成", true),
    ] {
        let bg = if primary { palette.brand } else { palette.key };
        let fg = if primary {
            palette.on_brand
        } else {
            palette.text
        };
        canvas.fill_round_rect(rect.x, rect.y, rect.w, rect.h, 12.0 * scale, bg);
        let style = text_style(
            15.0,
            scale,
            if primary {
                FontWeight(600)
            } else {
                FontWeight::REGULAR
            },
            fg,
            palette.text_gamma,
        );
        let sz = painter.measure(label, &style);
        painter.draw(
            canvas,
            label,
            &style,
            rect.x + (rect.w - sz.width) * 0.5,
            rect.y + (rect.h - sz.height) * 0.5,
        );
    }

    (total_h - area.h).max(0.0)
}

/// 拆词面板内容区域矩形。
pub fn pieces_area_rect(layout: &KeyboardLayout) -> PanelRect {
    let scale = layout.scale;
    let top = layout.strip_bottom_px() + 4.0 * scale;
    let bottom = (layout.height_px as f32 - PIECES_BAR_PT * scale).max(top + 1.0);
    PanelRect {
        x: 0.0,
        y: top,
        w: layout.width_px as f32,
        h: (bottom - top).max(1.0),
    }
}

/// 计算拆词面板最大滚动偏移。
pub fn pieces_panel_max_scroll(
    layout: &KeyboardLayout,
    pieces: &[String],
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> f32 {
    let area = pieces_area_rect(layout);
    let (_, total_h) = layout_piece_chips(pieces, layout, painter, palette);
    (total_h - area.h).max(0.0)
}

/// 精确命中一个拆词芯片下标。
pub fn piece_chip_at(
    layout: &KeyboardLayout,
    pieces: &[String],
    scroll_y: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    px: f32,
    py: f32,
) -> Option<usize> {
    let area = pieces_area_rect(layout);
    if !area.contains(px, py) {
        return None;
    }
    let content_y = py - area.y + scroll_y;
    let (chips, _) = layout_piece_chips(pieces, layout, painter, palette);
    chips.iter().position(|r| r.contains(px, content_y))
}

/// 滑动连选时查找离手指最近的拆词芯片下标（行优先再按水平中心距离）。
pub fn nearest_piece_chip(
    layout: &KeyboardLayout,
    pieces: &[String],
    scroll_y: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    px: f32,
    py: f32,
) -> Option<usize> {
    if pieces.is_empty() {
        return None;
    }
    let area = pieces_area_rect(layout);
    let clamped_y = py.clamp(area.y, area.y + area.h);
    let content_y = clamped_y - area.y + scroll_y;
    let (chips, _) = layout_piece_chips(pieces, layout, painter, palette);
    let best_row_y = chips
        .iter()
        .min_by(|a, b| {
            let da = (a.y + a.h * 0.5 - content_y).abs();
            let db = (b.y + b.h * 0.5 - content_y).abs();
            da.total_cmp(&db)
        })?
        .y;
    chips
        .iter()
        .enumerate()
        .filter(|(_, r)| (r.y - best_row_y).abs() < 1.0)
        .min_by(|(_, a), (_, b)| {
            let da = (a.x + a.w * 0.5 - px).abs();
            let db = (b.x + b.w * 0.5 - px).abs();
            da.total_cmp(&db)
        })
        .map(|(i, _)| i)
}

/// 拆词面板点击命中测试。
#[allow(clippy::too_many_arguments)]
pub fn hit_pieces_panel(
    layout: &KeyboardLayout,
    pieces: &[String],
    scroll_y: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    if pieces_back_rect(layout).contains(px, py) {
        return Some(PanelHit::PiecesBack);
    }
    let [all_r, copy_r, done_r] = pieces_bottom_rects(layout);
    if all_r.contains(px, py) {
        return Some(PanelHit::PiecesToggleAll);
    }
    if copy_r.contains(px, py) {
        return Some(PanelHit::PiecesCopy);
    }
    if done_r.contains(px, py) {
        return Some(PanelHit::PiecesDone);
    }
    piece_chip_at(layout, pieces, scroll_y, painter, palette, px, py)
        .map(PanelHit::PiecesToggleChip)
}

/// 导出拆词面板无障碍节点（含顶栏、底栏与当前可见的拆词芯片）。
pub fn pieces_accessibility_nodes(
    layout: &KeyboardLayout,
    pieces: &[String],
    selected: &[bool],
    scroll_y: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> Vec<AccessibilityNode> {
    let back_r = pieces_back_rect(layout);
    let [all_r, copy_r, done_r] = pieces_bottom_rects(layout);
    let mut nodes: Vec<AccessibilityNode> = [
        ("返回", back_r, false),
        ("全选", all_r, false),
        ("复制", copy_r, false),
        ("完成", done_r, true),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label, r, active))| AccessibilityNode {
        id: 1500 + i as u32,
        label: label.to_owned(),
        role: AccessibilityRole::Button,
        x: r.x,
        y: r.y,
        width: r.w,
        height: r.h,
        active,
    })
    .collect();
    let area = pieces_area_rect(layout);
    let (chips, _) = layout_piece_chips(pieces, layout, painter, palette);
    let mut next_id = 1510_u32;
    for (i, (piece, rect)) in pieces.iter().zip(chips).enumerate() {
        let top = area.y + rect.y - scroll_y;
        let bottom = top + rect.h;
        if bottom <= area.y || top >= area.y + area.h {
            continue;
        }
        let vis_top = top.max(area.y);
        let vis_bottom = bottom.min(area.y + area.h);
        if vis_bottom <= vis_top {
            continue;
        }
        nodes.push(AccessibilityNode {
            id: next_id,
            label: piece_display_label(piece),
            role: AccessibilityRole::Button,
            x: rect.x,
            y: vis_top,
            width: rect.w,
            height: vis_bottom - vis_top,
            active: selected.get(i).copied().unwrap_or(false),
        });
        next_id += 1;
    }
    nodes
}

pub(in crate::panel) fn layout_piece_chips(
    pieces: &[String],
    layout: &KeyboardLayout,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> (Vec<PanelRect>, f32) {
    let scale = layout.scale;
    let margin = 10.0 * scale;
    let gap = 6.0 * scale;
    let chip_h = PIECE_CHIP_PT * scale;
    let right = (layout.width_px as f32 - margin).max(margin + 40.0 * scale);
    let max_chip_w = (right - margin).max(40.0 * scale);
    let style = text_style(
        15.0,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );

    let mut chips = Vec::with_capacity(pieces.len());
    let mut x = margin;
    let mut y = 4.0 * scale;
    for piece in pieces {
        let label = piece_display_label(piece);
        let pad = if piece.chars().all(char::is_whitespace) {
            12.0 * scale
        } else {
            22.0 * scale
        };
        let w = (painter.measure(&label, &style).width + pad).clamp(28.0 * scale, max_chip_w);
        if x + w > right && x > margin {
            x = margin;
            y += chip_h + gap;
        }
        chips.push(PanelRect { x, y, w, h: chip_h });
        x += w + gap;
    }
    let total_h = if pieces.is_empty() {
        0.0
    } else {
        y + chip_h + gap
    };
    (chips, total_h)
}

/// 块上显示的文字：换行画 `↵`，制表符画 `⇥`，空格画 `␣`，连续多个带数量。
pub(crate) fn piece_display_label(piece: &str) -> String {
    if piece == "\n" || piece == "\r\n" || piece == "\r" {
        return "↵".to_owned();
    }
    if !piece.is_empty() && piece.chars().all(char::is_whitespace) {
        let mut counts: Vec<(char, usize)> = Vec::new();
        for ch in piece.chars() {
            if let Some((_, count)) = counts.iter_mut().find(|(c, _)| *c == ch) {
                *count += 1;
            } else {
                counts.push((ch, 1));
            }
        }
        return counts
            .into_iter()
            .map(|(ch, count)| {
                let mark = if ch == '\t' { "⇥" } else { "␣" };
                if count > 1 {
                    format!("{mark}{count}")
                } else {
                    mark.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    piece.replace('\n', "↵")
}

pub(in crate::panel) fn pieces_back_rect(layout: &KeyboardLayout) -> PanelRect {
    header_left_rect(layout)
}

pub(in crate::panel) fn pieces_bottom_rects(layout: &KeyboardLayout) -> [PanelRect; 3] {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let bar_h = PIECES_BAR_PT * scale;
    let top = layout.height_px as f32 - bar_h + 6.0 * scale;
    let bh = (bar_h - 12.0 * scale).max(1.0);
    let pad_x = 10.0 * scale;
    let gap = 8.0 * scale;
    let each = ((w - pad_x * 2.0 - gap * 2.0) / 3.0).max(1.0);
    [
        PanelRect {
            x: pad_x,
            y: top,
            w: each,
            h: bh,
        },
        PanelRect {
            x: pad_x + each + gap,
            y: top,
            w: each,
            h: bh,
        },
        PanelRect {
            x: pad_x + (each + gap) * 2.0,
            y: top,
            w: each,
            h: bh,
        },
    ]
}
