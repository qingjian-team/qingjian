//! 定制工具栏面板：已放工具的顺序、全部工具勾选与恢复默认，绘制、命中与无障碍节点。

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::panel::ToolbarTool;
use crate::panel::chrome::{
    content_card_rect, draw_content_card, draw_panel_header, draw_round_badge, fitted_style,
    header_left_rect, header_right_text_rect, text_style,
};
use crate::panel::hit::PanelHit;
use crate::panel::toolbar::badge::ToolBadge;
use crate::surface::icons::{PanelIcon, draw_panel_icon};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

/// 绘制定制工具栏面板（左上 ✓ + 中间下划线标题 + 右上「恢复默认」+ 16dp 圆角卡 + 矢量图标宫格）。
pub fn draw_toolbar_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    placed: &[ToolbarTool],
    scroll_y: f32,
) -> f32 {
    let scale = layout.scale;
    draw_panel_header(
        canvas,
        painter,
        layout,
        palette,
        &["定制工具栏"],
        0,
        PanelIcon::Check,
        None,
        Some("恢复默认"),
    );
    let card = draw_content_card(canvas, layout, palette);

    let (section_h, cell_h, all_top, content_h) = toolbar_panel_metrics(layout, placed.len());
    let cols = 5usize;
    let cell_w = card.w / cols as f32;

    canvas.push_clip(card.x, card.y, card.w, card.h, 16.0 * scale);
    let top = card.y - scroll_y;
    let sec_style = text_style(
        12.0,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let draw_sec = |canvas: &mut Canvas, painter: &mut TextPainter, title: &str, sec_top: f32| {
        let sz = painter.measure(title, &sec_style);
        painter.draw(
            canvas,
            title,
            &sec_style,
            card.x + 16.0 * scale,
            sec_top + section_h * 0.5 + 4.0 * scale - sz.height * 0.5,
        );
    };

    draw_sec(canvas, painter, "工具栏（按这个顺序排）", top);
    if placed.is_empty() {
        let empty = text_style(
            13.0,
            scale,
            FontWeight::REGULAR,
            palette.gloss,
            palette.text_gamma,
        );
        let esz = painter.measure("中间空着，从下面加", &empty);
        painter.draw(
            canvas,
            "中间空着，从下面加",
            &empty,
            card.x + (card.w - esz.width) * 0.5,
            top + section_h + (cell_h - esz.height) * 0.5,
        );
    } else {
        for (i, &tool) in placed.iter().enumerate() {
            draw_toolbar_cell(
                canvas,
                painter,
                palette,
                scale,
                card.x + (i % cols) as f32 * cell_w,
                top + section_h + (i / cols) as f32 * cell_h,
                cell_w,
                cell_h,
                tool,
                ToolBadge::Remove,
            );
        }
    }

    draw_sec(canvas, painter, "全部工具（点一下加到末尾）", top + all_top);
    for (i, &tool) in ToolbarTool::ALL.iter().enumerate() {
        let badge = if placed.contains(&tool) {
            ToolBadge::Placed
        } else {
            ToolBadge::Add
        };
        draw_toolbar_cell(
            canvas,
            painter,
            palette,
            scale,
            card.x + (i % cols) as f32 * cell_w,
            top + all_top + section_h + (i / cols) as f32 * cell_h,
            cell_w,
            cell_h,
            tool,
            badge,
        );
    }
    canvas.pop_clip();

    (content_h - card.h).max(0.0)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn draw_toolbar_cell(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tool: ToolbarTool,
    badge: ToolBadge,
) {
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let highlighted = matches!(badge, ToolBadge::Placed);
    let icon_color = if highlighted {
        palette.brand
    } else {
        palette.text
    };
    draw_panel_icon(
        canvas,
        tool.icon(),
        cx,
        cy - 10.0 * scale,
        26.0 * scale,
        icon_color,
    );
    let lbl_color = if highlighted {
        palette.brand
    } else {
        palette.gloss
    };
    let lbl = fitted_style(
        painter,
        tool.label(),
        12.0,
        (w - 4.0 * scale).max(1.0),
        scale,
        FontWeight::REGULAR,
        lbl_color,
        palette.text_gamma,
    );
    let sz = painter.measure(tool.label(), &lbl);
    painter.draw(
        canvas,
        tool.label(),
        &lbl,
        cx - sz.width * 0.5,
        cy + 18.0 * scale - sz.height * 0.5,
    );

    let bx = cx + 17.0 * scale;
    let by = cy - 24.0 * scale;
    let (bg, mark, fg) = match badge {
        ToolBadge::Remove => (palette.function_key, PanelIcon::Minus, palette.text),
        ToolBadge::Add => (palette.function_key, PanelIcon::Plus, palette.text),
        ToolBadge::Placed => (palette.brand, PanelIcon::Check, palette.on_brand),
    };
    draw_round_badge(canvas, bx, by, scale, bg, mark, fg);
}

/// 定制工具栏面板最大可滚动偏移（像素）。
pub fn toolbar_panel_max_scroll(layout: &KeyboardLayout, placed_len: usize) -> f32 {
    let card = content_card_rect(layout);
    let (_, _, _, content_h) = toolbar_panel_metrics(layout, placed_len);
    (content_h - card.h).max(0.0)
}

/// 定制工具栏面板点击命中测试。
pub fn hit_toolbar_panel(
    layout: &KeyboardLayout,
    placed: &[ToolbarTool],
    scroll_y: f32,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    if header_left_rect(layout).contains(px, py) {
        return Some(PanelHit::ToolbarSave);
    }
    if header_right_text_rect(layout).contains(px, py) {
        return Some(PanelHit::ToolbarReset);
    }
    let card = content_card_rect(layout);
    if !card.contains(px, py) {
        return None;
    }
    let (section_h, cell_h, all_top, _) = toolbar_panel_metrics(layout, placed.len());
    let cols = 5usize;
    let cell_w = card.w / cols as f32;
    let col = ((px - card.x) / cell_w)
        .floor()
        .clamp(0.0, (cols - 1) as f32) as usize;
    let in_content = py - card.y + scroll_y;
    if in_content >= all_top + section_h {
        let row = ((in_content - all_top - section_h) / cell_h).floor() as usize;
        ToolbarTool::ALL
            .get(row * cols + col)
            .copied()
            .map(PanelHit::ToolbarToggle)
    } else if in_content >= section_h && in_content < all_top {
        let row = ((in_content - section_h) / cell_h).floor() as usize;
        let idx = row * cols + col;
        (idx < placed.len()).then_some(PanelHit::ToolbarRemove(idx))
    } else {
        None
    }
}

/// 导出定制工具栏面板无障碍节点（含顶栏按钮、已选工具格与全部工具格）。
pub fn toolbar_panel_accessibility_nodes(
    layout: &KeyboardLayout,
    placed: &[ToolbarTool],
    scroll_y: f32,
) -> Vec<AccessibilityNode> {
    let done_r = header_left_rect(layout);
    let reset_r = header_right_text_rect(layout);
    let mut nodes = vec![
        AccessibilityNode {
            id: 1300,
            label: "完成".to_owned(),
            role: AccessibilityRole::Button,
            x: done_r.x,
            y: done_r.y,
            width: done_r.w,
            height: done_r.h,
            active: true,
        },
        AccessibilityNode {
            id: 1301,
            label: "恢复默认".to_owned(),
            role: AccessibilityRole::Button,
            x: reset_r.x,
            y: reset_r.y,
            width: reset_r.w,
            height: reset_r.h,
            active: false,
        },
    ];
    let card = content_card_rect(layout);
    let (section_h, cell_h, all_top, _) = toolbar_panel_metrics(layout, placed.len());
    let cols = 5usize;
    let cell_w = card.w / cols as f32;
    let mut next_id = 1310_u32;

    for (i, tool) in placed.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let top = card.y + section_h + row as f32 * cell_h - scroll_y;
        let bottom = top + cell_h;
        if bottom <= card.y || top >= card.y + card.h {
            continue;
        }
        let vis_top = top.max(card.y);
        let vis_bottom = bottom.min(card.y + card.h);
        if vis_bottom <= vis_top {
            continue;
        }
        nodes.push(AccessibilityNode {
            id: next_id,
            label: format!("移除{}", tool.label()),
            role: AccessibilityRole::Button,
            x: card.x + col as f32 * cell_w,
            y: vis_top,
            width: cell_w,
            height: vis_bottom - vis_top,
            active: true,
        });
        next_id += 1;
    }

    for (i, tool) in ToolbarTool::ALL.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let top = card.y + all_top + section_h + row as f32 * cell_h - scroll_y;
        let bottom = top + cell_h;
        if bottom <= card.y || top >= card.y + card.h {
            continue;
        }
        let vis_top = top.max(card.y);
        let vis_bottom = bottom.min(card.y + card.h);
        if vis_bottom <= vis_top {
            continue;
        }
        nodes.push(AccessibilityNode {
            id: next_id,
            label: tool.label().to_owned(),
            role: AccessibilityRole::Button,
            x: card.x + col as f32 * cell_w,
            y: vis_top,
            width: cell_w,
            height: vis_bottom - vis_top,
            active: placed.contains(tool),
        });
        next_id += 1;
    }

    nodes
}

pub(in crate::panel) fn toolbar_panel_metrics(
    layout: &KeyboardLayout,
    placed_len: usize,
) -> (f32, f32, f32, f32) {
    let scale = layout.scale;
    let section_h = 34.0 * scale;
    let cell_h = 68.0 * scale;
    let placed_rows = placed_len.div_ceil(5).max(1);
    let all_rows = ToolbarTool::ALL.len().div_ceil(5).max(1);
    let all_top = section_h + placed_rows as f32 * cell_h;
    let content_h = all_top + section_h + all_rows as f32 * cell_h + 8.0 * scale;
    (section_h, cell_h, all_top, content_h)
}
