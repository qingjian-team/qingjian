//! 所有覆盖面板共用的视觉组件：
//! 浮起圆角表头卡片、下划线 / 胶囊 / 竖列页签、
//! 圆角大卡片、圆底徽章与带底影键面，保证 9 个面板风格完全统一且绘制与命中同源。

use bamboo_slip::tiny_skia::PathBuilder;
use bamboo_slip::{Canvas, Color, FamilyId, FontSpec, FontWeight, TextPainter, TextStyle};

use crate::layout::{KeyboardLayout, ThumbSide};
use crate::surface::icons::{PanelIcon, draw_panel_icon, fill_circle};
use crate::theme::MobilePalette;

use super::rect::PanelRect;

/// 面板表头左右端图标槽逻辑宽度（点，与安卓 `PanelView.BACK_WIDTH_DP = 56f` 同值）。
pub const HEADER_BACK_WIDTH_PT: f32 = 56.0;

/// 定制工具栏表头右端「恢复默认」文字槽逻辑宽度（点，与安卓 `ToolbarPanel.RESET_WIDTH_DP = 100f` 同值）。
pub const HEADER_RESET_WIDTH_PT: f32 = 100.0;

/// 表头浮起圆角卡片像素矩形。
pub fn header_card_rect(layout: &KeyboardLayout) -> PanelRect {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let top = layout.strip_top_px();
    let h = layout.strip_height_px;
    let inset = 6.0 * scale;
    let bottom_inset = 4.0 * scale;
    PanelRect {
        x: inset,
        y: top + inset,
        w: (w - inset * 2.0).max(1.0),
        h: (h - inset - bottom_inset).max(1.0),
    }
}

/// 面板表头主返回/完成图标点击区：标准与左手便捷在左上，右手便捷镜像到右上（#990）。
pub fn header_left_rect(layout: &KeyboardLayout) -> PanelRect {
    let bw = HEADER_BACK_WIDTH_PT * layout.scale;
    let x = if layout.thumb_side == ThumbSide::Right {
        (layout.width_px as f32 - bw).max(0.0)
    } else {
        0.0
    };
    PanelRect {
        x,
        y: layout.strip_top_px(),
        w: bw,
        h: layout.strip_height_px,
    }
}

/// 面板表头次动作图标点击区（设置 / 清空 / 添加）：标准与左手便捷在右上，右手便捷镜像到左上。
pub fn header_right_icon_rect(layout: &KeyboardLayout) -> PanelRect {
    let rw = HEADER_BACK_WIDTH_PT * layout.scale;
    let x = if layout.thumb_side == ThumbSide::Right {
        0.0
    } else {
        (layout.width_px as f32 - rw).max(0.0)
    };
    PanelRect {
        x,
        y: layout.strip_top_px(),
        w: rw,
        h: layout.strip_height_px,
    }
}

/// 面板表头次动作文字点击区（如「恢复默认」）：标准与左手便捷在右上，右手便捷镜像到左上。
pub fn header_right_text_rect(layout: &KeyboardLayout) -> PanelRect {
    let rw = HEADER_RESET_WIDTH_PT * layout.scale;
    let x = if layout.thumb_side == ThumbSide::Right {
        0.0
    } else {
        (layout.width_px as f32 - rw).max(0.0)
    };
    PanelRect {
        x,
        y: layout.strip_top_px(),
        w: rw,
        h: layout.strip_height_px,
    }
}

/// 计算表头下划线页签（`Tabs.Style.UNDERLINE`）每个页签的像素槽位（绘制与命中共用）。
pub fn header_tab_rects(layout: &KeyboardLayout, count: usize, right_wide: bool) -> Vec<PanelRect> {
    if count == 0 {
        return Vec::new();
    }
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let card = header_card_rect(layout);
    let back_pad = HEADER_BACK_WIDTH_PT * scale;
    let action_pad = if right_wide {
        HEADER_RESET_WIDTH_PT * scale
    } else {
        HEADER_BACK_WIDTH_PT * scale
    };
    let (left, right_pad) = if layout.thumb_side == ThumbSide::Right {
        (action_pad, back_pad)
    } else {
        (back_pad, action_pad)
    };
    let right = (w - right_pad).max(left + 1.0);
    let each = (right - left) / count as f32;
    (0..count)
        .map(|i| PanelRect {
            x: left + each * i as f32,
            y: card.y,
            w: each,
            h: card.h,
        })
        .collect()
}

/// 面板下方 16dp 圆角白色大卡片区域。
pub fn content_card_rect(layout: &KeyboardLayout) -> PanelRect {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let top = layout.strip_bottom_px();
    let pad_x = 10.0 * scale;
    let pad_bottom = 8.0 * scale;
    PanelRect {
        x: pad_x,
        y: top,
        w: (w - pad_x * 2.0).max(1.0),
        h: (h - top - pad_bottom).max(1.0),
    }
}

/// 绘制面板统一浮起圆角表头卡片（左图标 + 中间下划线页签 + 右图标或文字）。
#[allow(clippy::too_many_arguments)]
pub fn draw_panel_header(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    labels: &[&str],
    selected: usize,
    left_icon: PanelIcon,
    right_icon: Option<PanelIcon>,
    right_text: Option<&str>,
) {
    let scale = layout.scale;
    let card = header_card_rect(layout);
    let radius = 14.0 * scale;

    // 1dp 底影 + 表面色卡片
    canvas.fill_round_rect(
        card.x,
        card.y + scale,
        card.w,
        card.h,
        radius,
        palette.shadow,
    );
    canvas.fill_round_rect(card.x, card.y, card.w, card.h, radius, palette.key);

    let cy = card.y + card.h * 0.5;
    let back_rect = header_left_rect(layout);
    let left_color = if left_icon == PanelIcon::Back {
        palette.text
    } else {
        palette.brand
    };
    draw_panel_icon(
        canvas,
        left_icon,
        back_rect.x + back_rect.w * 0.5,
        cy,
        24.0 * scale,
        left_color,
    );

    let right_wide = right_text.is_some();
    let tab_rects = header_tab_rects(layout, labels.len(), right_wide);
    for (i, (&label, rect)) in labels.iter().zip(tab_rects.iter()).enumerate() {
        let chosen = i == selected;
        let style = text_style(
            16.0,
            scale,
            if chosen {
                FontWeight(600)
            } else {
                FontWeight::REGULAR
            },
            if chosen {
                palette.on_pressed
            } else {
                palette.gloss
            },
            palette.text_gamma,
        );
        let sz = painter.measure(label, &style);
        let cx = rect.x + rect.w * 0.5;
        painter.draw(
            canvas,
            label,
            &style,
            cx - sz.width * 0.5,
            cy - sz.height * 0.5,
        );
        if chosen {
            // 底部 26dp × 3dp 圆角品牌色短指示线
            canvas.fill_round_rect(
                cx - 13.0 * scale,
                card.y + card.h - 9.0 * scale,
                26.0 * scale,
                3.0 * scale,
                1.5 * scale,
                palette.brand,
            );
        }
    }

    if let Some(icon) = right_icon {
        let rr = header_right_icon_rect(layout);
        draw_panel_icon(
            canvas,
            icon,
            rr.x + rr.w * 0.5,
            cy,
            24.0 * scale,
            palette.gloss,
        );
    } else if let Some(text) = right_text {
        let rr = header_right_text_rect(layout);
        let style = text_style(
            14.0,
            scale,
            FontWeight::REGULAR,
            palette.brand,
            palette.text_gamma,
        );
        let sz = painter.measure(text, &style);
        painter.draw(
            canvas,
            text,
            &style,
            rr.x + (rr.w - sz.width) * 0.5,
            cy - sz.height * 0.5,
        );
    }
}

/// 绘制下方 16dp 圆角表面色大卡片。
pub fn draw_content_card(
    canvas: &mut Canvas,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
) -> PanelRect {
    let card = content_card_rect(layout);
    canvas.fill_round_rect(
        card.x,
        card.y,
        card.w,
        card.h,
        16.0 * layout.scale,
        palette.key,
    );
    card
}

/// 绘制带 1dp 底影的圆角瓦片。
pub fn draw_tile_plate(
    canvas: &mut Canvas,
    rect: PanelRect,
    radius: f32,
    color: Color,
    scale: f32,
    palette: &MobilePalette,
) {
    canvas.fill_round_rect(
        rect.x,
        rect.y + scale,
        rect.w,
        rect.h,
        radius,
        palette.shadow,
    );
    canvas.fill_round_rect(rect.x, rect.y, rect.w, rect.h, radius, color);
}

/// 绘制品牌色圆底白勾徽章（半径 7.5dp）。
pub fn draw_check_badge(
    canvas: &mut Canvas,
    cx: f32,
    cy: f32,
    scale: f32,
    palette: &MobilePalette,
) {
    draw_round_badge(
        canvas,
        cx,
        cy,
        scale,
        palette.brand,
        PanelIcon::Check,
        palette.on_brand,
    );
}

/// 绘制半径 7.5dp 的圆形图标角标（`−` / `+` / `✓`）。
pub fn draw_round_badge(
    canvas: &mut Canvas,
    cx: f32,
    cy: f32,
    scale: f32,
    bg: Color,
    icon: PanelIcon,
    fg: Color,
) {
    fill_circle(canvas, cx, cy, 7.5 * scale, bg);
    draw_panel_icon(canvas, icon, cx, cy, 13.0 * scale, fg);
}

/// 绘制圆角矩形描边（用于键盘选择框、编辑板「开始选择」按钮等）。
#[allow(clippy::too_many_arguments)]
pub fn stroke_round_rect(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    stroke_width: f32,
    color: Color,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    if let Some(path) = pb.finish() {
        canvas.stroke_path_round(&path, stroke_width, color);
    }
}

/// 计算横向胶囊页签栏按自然字宽排布的槽位与最大滚动距离。
pub fn pill_tab_rects(
    painter: &mut TextPainter,
    bounds: PanelRect,
    labels: &[&str],
    scroll_px: f32,
    scale: f32,
    palette: &MobilePalette,
) -> (Vec<PanelRect>, f32) {
    if labels.is_empty() {
        return (Vec::new(), 0.0);
    }
    let pad = 14.0 * scale;
    let measure_style = text_style(
        15.0,
        scale,
        FontWeight(600),
        palette.text,
        palette.text_gamma,
    );
    let widths: Vec<f32> = labels
        .iter()
        .map(|lbl| painter.measure(lbl, &measure_style).width + pad * 2.0)
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + 12.0 * scale;
    let max_scroll = (total_w - bounds.w).max(0.0);
    let offset = scroll_px.clamp(0.0, max_scroll);
    let mut x = bounds.x + 6.0 * scale - offset;
    let rects = widths
        .into_iter()
        .map(|w| {
            let r = PanelRect {
                x,
                y: bounds.y,
                w,
                h: bounds.h,
            };
            x += w;
            r
        })
        .collect();
    (rects, max_scroll)
}

/// 计算竖排胶囊分类栏每项固定 46dp 高的槽位与最大滚动距离。
pub fn column_tab_rects(
    bounds: PanelRect,
    count: usize,
    scroll_px: f32,
    scale: f32,
) -> (Vec<PanelRect>, f32) {
    if count == 0 {
        return (Vec::new(), 0.0);
    }
    let each = 46.0 * scale;
    let max_scroll = (each * count as f32 - bounds.h).max(0.0);
    let offset = scroll_px.clamp(0.0, max_scroll);
    let rects = (0..count)
        .map(|i| PanelRect {
            x: bounds.x,
            y: bounds.y + each * i as f32 - offset,
            w: bounds.w,
            h: each,
        })
        .collect();
    (rects, max_scroll)
}

/// 绘制横向胶囊页签（按自然宽度从左排起、严格 clipRect 裁切，支持横滑滚动）。
#[allow(clippy::too_many_arguments)]
pub fn draw_pill_tabs(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    bounds: PanelRect,
    labels: &[&str],
    selected: usize,
    scroll_px: f32,
    scale: f32,
    palette: &MobilePalette,
) {
    let (rects, _) = pill_tab_rects(painter, bounds, labels, scroll_px, scale, palette);
    let cy = bounds.y + bounds.h * 0.5;
    let pill_half_h = (16.0 * scale).min(bounds.h * 0.42);
    canvas.push_clip(bounds.x, bounds.y, bounds.w, bounds.h, 0.0);
    for (i, (&label, rect)) in labels.iter().zip(rects.iter()).enumerate() {
        if rect.x > bounds.x + bounds.w || rect.x + rect.w < bounds.x {
            continue;
        }
        let chosen = i == selected;
        if chosen {
            canvas.fill_round_rect(
                rect.x + 3.0 * scale,
                cy - pill_half_h,
                (rect.w - 6.0 * scale).max(1.0),
                pill_half_h * 2.0,
                9.0 * scale,
                palette.pressed,
            );
        }
        let style = text_style(
            15.0,
            scale,
            if chosen {
                FontWeight(600)
            } else {
                FontWeight::REGULAR
            },
            if chosen {
                palette.on_pressed
            } else {
                palette.gloss
            },
            palette.text_gamma,
        );
        let sz = painter.measure(label, &style);
        painter.draw(
            canvas,
            label,
            &style,
            rect.x + (rect.w - sz.width) * 0.5,
            cy - sz.height * 0.5,
        );
    }
    canvas.pop_clip();
}

/// 绘制竖排胶囊分类栏（每项 46dp 高、严格 clipRect 裁切，支持竖滑滚动）。
#[allow(clippy::too_many_arguments)]
pub fn draw_column_tabs(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    bounds: PanelRect,
    labels: &[&str],
    selected: usize,
    scroll_px: f32,
    scale: f32,
    palette: &MobilePalette,
) {
    if labels.is_empty() {
        return;
    }
    let (rects, _) = column_tab_rects(bounds, labels.len(), scroll_px, scale);
    canvas.push_clip(bounds.x, bounds.y, bounds.w, bounds.h, 0.0);
    for (i, (&label, rect)) in labels.iter().zip(rects.iter()).enumerate() {
        if rect.y > bounds.y + bounds.h || rect.y + rect.h < bounds.y {
            continue;
        }
        let chosen = i == selected;
        if chosen {
            canvas.fill_round_rect(
                rect.x + 4.0 * scale,
                rect.y + 4.0 * scale,
                (rect.w - 8.0 * scale).max(1.0),
                (rect.h - 8.0 * scale).max(1.0),
                9.0 * scale,
                palette.pressed,
            );
        }
        let max_w = (rect.w - 8.0 * scale).max(1.0);
        let style = fitted_style(
            painter,
            label,
            14.0,
            max_w,
            scale,
            if chosen {
                FontWeight(600)
            } else {
                FontWeight::REGULAR
            },
            if chosen {
                palette.on_pressed
            } else {
                palette.gloss
            },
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
    canvas.pop_clip();
}

/// 测宽自适应缩放字号。
#[allow(clippy::too_many_arguments)]
pub fn fitted_style(
    painter: &mut TextPainter,
    text: &str,
    base_pt: f32,
    max_width_px: f32,
    scale: f32,
    weight: FontWeight,
    color: Color,
    gamma: f32,
) -> TextStyle {
    let base = text_style(base_pt, scale, weight, color, gamma);
    let w = painter.measure(text, &base).width;
    if w > max_width_px && w > 0.0 && max_width_px > 0.0 {
        let shrunk = (base_pt * max_width_px / w).max(8.0);
        text_style(shrunk, scale, weight, color, gamma)
    } else {
        base
    }
}

/// 构造统一字体样式。
pub fn text_style(
    points: f32,
    scale: f32,
    weight: FontWeight,
    color: Color,
    gamma: f32,
) -> TextStyle {
    let size_px = points * scale;
    let spec = FontSpec {
        size: size_px,
        line_height: size_px * 1.2,
        weight,
        italic: false,
        family: FamilyId(0),
    };
    TextStyle::new(spec, points, color, gamma)
}

pub(crate) fn panel_card_rect(layout: &KeyboardLayout) -> PanelRect {
    content_card_rect(layout)
}
