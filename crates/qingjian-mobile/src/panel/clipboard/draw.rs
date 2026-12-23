//! 剪贴板与常用语面板的绘制与滚动上限。

use crate::layout::KeyboardLayout;
use crate::overlays::ImageCache;
use crate::panel::chrome::{draw_panel_header, draw_pill_tabs, header_right_icon_rect, text_style};
use crate::panel::clipboard::DELETE_RED;
use crate::panel::clipboard::data::ClipboardData;
use crate::panel::clipboard::layout::CARD_ACTIONS_PT;
use crate::panel::clipboard::layout::CARD_BADGE_ROW_PT;
use crate::panel::clipboard::layout::CARD_BASE_PT;
use crate::panel::clipboard::layout::CARD_CODE_SP;
use crate::panel::clipboard::layout::CARD_COLLAPSED_MAX_CHARS;
use crate::panel::clipboard::layout::CARD_COLLAPSED_MAX_LINES;
use crate::panel::clipboard::layout::CARD_EXPANDED_MAX_CHARS;
use crate::panel::clipboard::layout::CARD_EXPANDED_MAX_LINES;
use crate::panel::clipboard::layout::CARD_IMAGE_PT;
use crate::panel::clipboard::layout::CARD_LINE_HEIGHT_MULT;
use crate::panel::clipboard::layout::CARD_PAD_Y_PT;
use crate::panel::clipboard::layout::CARD_TEXT_SP;
use crate::panel::clipboard::layout::GROUP_BAR_PT;
use crate::panel::clipboard::layout::SUMMARY_PT;
use crate::panel::clipboard::layout::build_code_spans;
use crate::panel::clipboard::layout::clip_to_width;
use crate::panel::clipboard::layout::clipboard_card_rects;
use crate::panel::clipboard::layout::phrase_group_bar_rect;
use crate::panel::clipboard::layout::wrap_card_lines;
use crate::panel::rect::PanelRect;
use crate::surface::icons::{PanelIcon, draw_panel_icon};
use crate::theme::MobilePalette;
use bamboo_slip::tiny_skia::Transform;
use bamboo_slip::{Canvas, FontWeight, TextPainter};
use qingjian_core::code::looks_like_code;

/// 绘制剪贴板 / 常用语面板，并返回当前列表最大滚动偏移。
#[allow(clippy::too_many_arguments)]
pub fn draw_clipboard_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    image_cache: &mut ImageCache,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    data: &ClipboardData,
    tab: usize,
    group_idx: usize,
    group_scroll_px: f32,
    expanded: Option<usize>,
    clear_armed: bool,
    scroll_y: f32,
    swipe_index: Option<usize>,
    swipe_offset_px: f32,
    clipboard_limit: usize,
    code_highlight: bool,
) -> f32 {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let header_top = layout.strip_top_px();
    let header_h = layout.strip_height_px;
    let header_bottom = layout.strip_bottom_px();
    let showing_phrases = tab == 1;

    // 浮起圆角表头：返回 | 剪贴板 / 常用语 | 右上垃圾桶 / 加号
    draw_panel_header(
        canvas,
        painter,
        layout,
        palette,
        &["剪贴板", "常用语"],
        usize::from(showing_phrases),
        PanelIcon::Back,
        Some(if showing_phrases {
            PanelIcon::Plus
        } else {
            PanelIcon::Trash
        }),
        None,
    );
    if !showing_phrases && clear_armed {
        let rr = header_right_icon_rect(layout);
        draw_panel_icon(
            canvas,
            PanelIcon::Trash,
            rr.x + rr.w * 0.5,
            header_top + (header_h + 2.0 * scale) * 0.5,
            24.0 * scale,
            DELETE_RED,
        );
    }

    // 摘要栏
    let summary = if showing_phrases {
        format!("共 {} 条常用语，打输入码可直接出", data.phrases.len())
    } else if clear_armed {
        if layout.thumb_side == crate::layout::ThumbSide::Right {
            "再点一次左上角清空全部剪贴板".to_owned()
        } else {
            "再点一次右上角清空全部剪贴板".to_owned()
        }
    } else if clipboard_limit > 0 {
        format!("共 {}/{} 条", data.clips.len(), clipboard_limit)
    } else {
        format!("共 {} 条", data.clips.len())
    };
    let sum_style = text_style(
        12.5,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let ssz = painter.measure(&summary, &sum_style);
    painter.draw(
        canvas,
        &summary,
        &sum_style,
        (w - ssz.width) * 0.5,
        header_bottom + (SUMMARY_PT * scale - ssz.height) * 0.5,
    );

    let list_r = clipboard_list_rect(layout, showing_phrases);
    let shown_phrases = if showing_phrases {
        data.phrases_in_group(group_idx)
    } else {
        Vec::new()
    };
    let count = if showing_phrases {
        shown_phrases.len()
    } else {
        data.clips.len()
    };
    let (card_rects, total_h) =
        clipboard_card_rects(layout, data, showing_phrases, group_idx, expanded);

    canvas.push_clip(list_r.x, list_r.y, list_r.w, list_r.h, 0.0);
    if count == 0 {
        let empty = if showing_phrases {
            "这组还没有常用语，点右上角 + 加一条"
        } else {
            "复制的文字和图片会出现在这里"
        };
        let empty_style = text_style(
            14.0,
            scale,
            FontWeight::REGULAR,
            palette.gloss,
            palette.text_gamma,
        );
        let esz = painter.measure(empty, &empty_style);
        painter.draw(
            canvas,
            empty,
            &empty_style,
            (w - esz.width) * 0.5,
            list_r.y + 52.0 * scale,
        );
    } else {
        let radius = 12.0 * scale;
        let card_style = text_style(
            CARD_TEXT_SP,
            scale,
            FontWeight::REGULAR,
            palette.text,
            palette.text_gamma,
        );
        let code_body_style = text_style(
            CARD_CODE_SP,
            scale,
            FontWeight::REGULAR,
            palette.text,
            palette.text_gamma,
        );
        let code_style = text_style(
            11.5,
            scale,
            FontWeight(500),
            palette.brand,
            palette.text_gamma,
        );
        for (i, &(rect, body_h)) in card_rects.iter().enumerate() {
            let top = list_r.y + rect.y - scroll_y;
            let bottom = top + rect.h;
            if bottom < list_r.y || top > list_r.y + list_r.h {
                continue;
            }
            let swiping = !showing_phrases && swipe_index == Some(i) && swipe_offset_px < -1.0;
            if swiping {
                canvas.fill_round_rect(rect.x, top, rect.w, rect.h, radius, DELETE_RED);
                let del_style = text_style(
                    15.0,
                    scale,
                    FontWeight::REGULAR,
                    palette.on_brand,
                    palette.text_gamma,
                );
                let dsz = painter.measure("删除", &del_style);
                let cy = top + body_h * 0.5;
                let right = rect.x + rect.w - 14.0 * scale;
                draw_panel_icon(
                    canvas,
                    PanelIcon::Trash,
                    right - dsz.width - 14.0 * scale,
                    cy,
                    18.0 * scale,
                    palette.on_brand,
                );
                painter.draw(
                    canvas,
                    "删除",
                    &del_style,
                    right - dsz.width,
                    cy - dsz.height * 0.5,
                );
            }
            let draw_x = if swiping {
                rect.x + swipe_offset_px
            } else {
                rect.x
            };
            canvas.fill_round_rect(draw_x, top, rect.w, rect.h, radius, palette.key);

            // 右上展开切换矢量图标（Expand / Collapse）
            let is_exp = expanded == Some(i);
            let toggle_w = 34.0 * scale;
            let base_h = CARD_BASE_PT * scale;

            let (raw_text, badge) = if showing_phrases {
                let p = shown_phrases[i];
                (
                    p.text.as_str(),
                    (!p.code.is_empty()).then_some(p.code.as_str()),
                )
            } else {
                let c = &data.clips[i];
                let preview = if c.text.is_empty() && c.image_path.is_some() {
                    "[图片]"
                } else {
                    c.text.as_str()
                };
                (preview, None)
            };

            let tx = draw_x + 14.0 * scale;
            let avail_px = (rect.w - toggle_w - 22.0 * scale).max(20.0 * scale);
            let is_image_card = !showing_phrases && data.clips[i].image_path.is_some();
            if is_image_card {
                let thumb_h = CARD_IMAGE_PT * scale;
                let ty = top + CARD_PAD_Y_PT * scale;
                let path = data.clips[i].image_path.as_deref().unwrap_or("");
                let target_px = (thumb_h * 1.25).round().max(64.0) as u32;
                if let Some(pixmap) = image_cache.get_thumbnail(path, target_px) {
                    let pw = pixmap.width().max(1) as f32;
                    let ph = pixmap.height().max(1) as f32;
                    let draw_w = (pw * thumb_h / ph).min(avail_px).max(1.0);
                    canvas.push_clip(tx, ty, draw_w, thumb_h, 6.0 * scale);
                    // 按高度等比缩放，超出卡片宽度的部分裁掉
                    let fit = thumb_h / ph;
                    let transform = Transform::from_scale(fit, fit).post_translate(tx, ty);
                    canvas.draw_transformed(pixmap, transform, 1.0);
                    canvas.pop_clip();
                } else {
                    let img_label = "[图片]";
                    let isz = painter.measure(img_label, &code_style);
                    painter.draw(
                        canvas,
                        img_label,
                        &code_style,
                        tx,
                        ty + (thumb_h - isz.height) * 0.5,
                    );
                }
            } else {
                let is_code = !showing_phrases && looks_like_code(raw_text);
                let font_sp = if is_code { CARD_CODE_SP } else { CARD_TEXT_SP };
                let style = if is_code {
                    &code_body_style
                } else {
                    &card_style
                };
                let max_lines = if is_exp {
                    CARD_EXPANDED_MAX_LINES
                } else {
                    CARD_COLLAPSED_MAX_LINES
                };
                let max_chars = if is_exp {
                    CARD_EXPANDED_MAX_CHARS
                } else {
                    CARD_COLLAPSED_MAX_CHARS
                };
                let lines = wrap_card_lines(
                    raw_text,
                    avail_px / scale,
                    font_sp,
                    max_lines,
                    max_chars,
                    is_code,
                );
                let line_h = font_sp * CARD_LINE_HEIGHT_MULT * scale;
                let mut content_y = top + CARD_PAD_Y_PT * scale;
                if let Some(code) = badge {
                    let csz = painter.measure(code, &code_style);
                    let pill_w = csz.width + 10.0 * scale;
                    let pill_h = 18.0 * scale;
                    canvas.fill_round_rect(
                        tx,
                        content_y,
                        pill_w,
                        pill_h,
                        5.0 * scale,
                        palette.function_key,
                    );
                    painter.draw(
                        canvas,
                        code,
                        &code_style,
                        tx + 5.0 * scale,
                        content_y + (pill_h - csz.height) * 0.5,
                    );
                    content_y += CARD_BADGE_ROW_PT * scale;
                } else if lines.len() <= 1 {
                    let single_h = painter
                        .measure(lines.first().map(String::as_str).unwrap_or("A"), style)
                        .height;
                    content_y = top + (body_h - single_h) * 0.5;
                }
                for (li, line) in lines.iter().enumerate() {
                    let clipped = clip_to_width(painter, line, style, avail_px);
                    let ly = content_y + li as f32 * line_h;
                    if is_code && code_highlight {
                        let spans = build_code_spans(&clipped, palette);
                        if spans.is_empty() {
                            painter.draw(canvas, &clipped, style, tx, ly);
                        } else {
                            painter.draw_colored(canvas, &clipped, style, (tx, ly), None, &spans);
                        }
                    } else {
                        painter.draw(canvas, &clipped, style, tx, ly);
                    }
                }
            }

            draw_panel_icon(
                canvas,
                if is_exp {
                    PanelIcon::Collapse
                } else {
                    PanelIcon::Expand
                },
                draw_x + rect.w - toggle_w * 0.5,
                top + (base_h.min(body_h)) * 0.5,
                18.0 * scale,
                palette.gloss,
            );

            if is_exp {
                let act_y = top + body_h;
                let div = (0.7 * scale).max(1.0);
                canvas.fill_rect(
                    draw_x + 12.0 * scale,
                    act_y,
                    (rect.w - 24.0 * scale).max(1.0),
                    div,
                    palette.faint,
                );
                let actions: &[(PanelIcon, &str)] = if showing_phrases {
                    &[
                        (PanelIcon::Pen, "编辑"),
                        (PanelIcon::Top, "移至首位"),
                        (PanelIcon::Trash, "删除"),
                    ]
                } else if is_image_card {
                    &[(PanelIcon::Save, "保存相册"), (PanelIcon::Trash, "删除")]
                } else {
                    &[
                        (PanelIcon::Pen, "编辑"),
                        (PanelIcon::Phrases, "常用语"),
                        (PanelIcon::Split, "拆词"),
                        (PanelIcon::Trash, "删除"),
                    ]
                };
                let each = rect.w / actions.len() as f32;
                let act_h = CARD_ACTIONS_PT * scale;
                let act_cy = act_y + act_h * 0.5;
                for (ai, &(icon, alabel)) in actions.iter().enumerate() {
                    let color = if alabel == "删除" {
                        DELETE_RED
                    } else {
                        palette.gloss
                    };
                    let astyle =
                        text_style(12.5, scale, FontWeight::REGULAR, color, palette.text_gamma);
                    let asz = painter.measure(alabel, &astyle);
                    let icon_sz = 16.0 * scale;
                    let gap = 4.0 * scale;
                    let total = icon_sz + gap + asz.width;
                    let ax = draw_x + ai as f32 * each + (each - total) * 0.5;
                    draw_panel_icon(canvas, icon, ax + icon_sz * 0.5, act_cy, icon_sz, color);
                    painter.draw(
                        canvas,
                        alabel,
                        &astyle,
                        ax + icon_sz + gap,
                        act_cy - asz.height * 0.5,
                    );
                }
            }
        }
    }
    canvas.pop_clip();

    // 常用语底部分组栏（胶囊页签，支持横向滚动）
    if showing_phrases {
        let bounds = phrase_group_bar_rect(layout);
        let labels: Vec<&str> = data.groups.iter().map(String::as_str).collect();
        draw_pill_tabs(
            canvas,
            painter,
            bounds,
            &labels,
            group_idx,
            group_scroll_px,
            scale,
            palette,
        );
    }

    (total_h - list_r.h).max(0.0)
}

/// 剪贴板 / 常用语面板最大滚动偏移。
pub fn clipboard_panel_max_scroll(
    layout: &KeyboardLayout,
    data: &ClipboardData,
    tab: usize,
    group_idx: usize,
    expanded: Option<usize>,
) -> f32 {
    let showing_phrases = tab == 1;
    let list_r = clipboard_list_rect(layout, showing_phrases);
    let (_, total_h) = clipboard_card_rects(layout, data, showing_phrases, group_idx, expanded);
    (total_h - list_r.h).max(0.0)
}

/// 剪贴板列表区域矩形（供滚动与左滑删除范围判断）。
pub fn clipboard_list_rect(layout: &KeyboardLayout, showing_phrases: bool) -> PanelRect {
    let scale = layout.scale;
    let top = layout.strip_bottom_px() + SUMMARY_PT * scale;
    let bottom = if showing_phrases {
        layout.height_px as f32 - GROUP_BAR_PT * scale
    } else {
        layout.height_px as f32 - 4.0 * scale
    };
    PanelRect {
        x: 0.0,
        y: top,
        w: layout.width_px as f32,
        h: (bottom - top).max(1.0),
    }
}
