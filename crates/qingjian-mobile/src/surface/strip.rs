//! 候选条：候选、拼音行、释义片段与差异高亮。

use crate::layout::GlossTone;
use crate::panel::{draw_expand_button, draw_idle_toolbar, draw_resize_handle, expand_button_rect};
use crate::session::DisplayCandidate;
use crate::surface::SurfaceFrame;
use crate::surface::icons::{PanelIcon, draw_panel_icon};
use crate::surface::key::text_style;
use bamboo_slip::{Canvas, Color, FontWeight, TextPainter};

pub(in crate::surface) fn draw_strip(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    frame: &SurfaceFrame<'_>,
) {
    let layout = frame.layout;
    let palette = frame.palette;
    let scale = layout.scale;
    let strip_top = layout.strip_top_px();
    let strip_h = layout.strip_height_px;
    let strip_bottom = layout.strip_bottom_px();
    let w = layout.width_px as f32;

    if frame.resizing {
        draw_resize_handle(
            canvas,
            painter,
            layout,
            palette,
            layout.metrics.height_percent,
        );
        return;
    }

    // 非组句空闲态：浮起圆角工具栏卡片（底板为 palette.board，无底部分隔线）
    if frame.preedit.is_empty() && frame.candidates.is_empty() {
        draw_idle_toolbar(
            canvas,
            layout,
            palette,
            frame.toolbar_tools,
            frame.traditional,
            frame.toolbar_scroll_px,
            frame.tools_replaced,
        );
        return;
    }

    // 组句态：候选条表面底色 + 底部 0.7dp 细线
    let div_h = (0.7 * scale).max(1.0);
    canvas.fill_rect(0.0, strip_top, w, strip_h, palette.strip_bg);

    let ts = frame.text_scale.clamp(0.75, 1.5);
    let (expand_x, _, _, _) = expand_button_rect(layout);
    let candidates_top = if !frame.preedit.is_empty() {
        let preedit_style = text_style(
            13.0 * ts,
            scale,
            FontWeight::REGULAR,
            palette.gloss,
            palette.text_gamma,
        );
        let origin_x = 12.0 * scale;
        let origin_y = strip_top + 4.0 * scale;
        canvas.push_clip(0.0, strip_top, expand_x, strip_h * 0.42, 0.0);
        painter.draw(canvas, frame.preedit, &preedit_style, origin_x, origin_y);
        let full_sz = painter.measure(frame.preedit, &preedit_style);
        let chars: Vec<char> = frame.preedit.chars().collect();
        let pin_end = frame.preedit_pinned.1.min(chars.len());
        let pin_start = frame.preedit_pinned.0.min(pin_end);
        if pin_start < pin_end {
            let prefix_start: String = chars[..pin_start].iter().collect();
            let prefix_end: String = chars[..pin_end].iter().collect();
            let x0 = if pin_start == 0 {
                0.0
            } else {
                painter.measure(&prefix_start, &preedit_style).width
            };
            let x1 = painter.measure(&prefix_end, &preedit_style).width;
            let ul_h = (1.25 * scale).max(1.0);
            canvas.fill_rect(
                origin_x + x0,
                origin_y + full_sz.height - ul_h,
                (x1 - x0).max(1.0),
                ul_h,
                palette.gloss,
            );
        }
        let cursor = frame.preedit_cursor.min(chars.len());
        let caret_x = if cursor == 0 {
            0.0
        } else if cursor >= chars.len() {
            full_sz.width
        } else {
            let before: String = chars[..cursor].iter().collect();
            painter.measure(&before, &preedit_style).width
        };
        let caret_w = (1.5 * scale).max(1.0);
        let caret_h = full_sz.height.max(12.0 * ts * scale);
        canvas.fill_rect(
            origin_x + caret_x,
            origin_y,
            caret_w,
            caret_h,
            palette.brand,
        );
        canvas.pop_clip();
        strip_top + strip_h * 0.34
    } else {
        strip_top
    };

    let word_style_normal = text_style(
        18.0 * ts,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    let word_style_lead = text_style(
        18.0 * ts,
        scale,
        FontWeight(500),
        palette.brand,
        palette.text_gamma,
    );
    let word_style_cloud = text_style(
        18.0 * ts,
        scale,
        FontWeight::REGULAR,
        palette.cloud,
        palette.text_gamma,
    );
    let radius = 6.0 * scale;
    let cloud_icon_px = 15.0 * ts * scale;
    let cloud_total_w = cloud_icon_px + 3.0 * scale;
    // 通讯录人头标 11pt，与安卓候选条同值
    let contact_mark_px = 11.0 * scale;

    canvas.push_clip(0.0, strip_top, expand_x, strip_h, 0.0);
    for slot in frame.candidates {
        if slot.x + slot.width < 0.0 || slot.x > expand_x {
            continue;
        }
        let highlighted = frame.highlighted_candidate == Some(slot.index);
        if highlighted {
            canvas.fill_round_rect(
                slot.x,
                slot.y,
                slot.width,
                slot.height,
                radius,
                palette.pressed,
            );
        }
        let word_style_pressed = highlighted.then(|| {
            text_style(
                18.0 * ts,
                scale,
                if slot.index == 0 {
                    FontWeight(500)
                } else {
                    FontWeight::REGULAR
                },
                palette.on_pressed,
                palette.text_gamma,
            )
        });
        let word_style = if let Some(pressed_style) = word_style_pressed.as_ref() {
            pressed_style
        } else if slot.index == 0 {
            &word_style_lead
        } else if slot.cloud {
            &word_style_cloud
        } else {
            &word_style_normal
        };
        // 高亮底上的译词、云朵、人头统一用 `on_pressed_gloss`
        let minor = |normal: Color| {
            if highlighted {
                palette.on_pressed_gloss
            } else {
                normal
            }
        };
        let word_size = painter.measure(&slot.word, word_style);
        let icon_w = if slot.cloud { cloud_total_w } else { 0.0 };
        let group_x = slot.x + (slot.width - (word_size.width + icon_w)) * 0.5;
        let word_x = group_x + icon_w;
        let diff_spans: Vec<(std::ops::Range<usize>, Color)> =
            if !highlighted && slot.index > 0 && !slot.diff.is_empty() {
                build_diff_spans(slot.word.len(), &slot.diff, word_style.color, palette.brand)
            } else {
                Vec::new()
            };
        if slot.gloss_segments.is_empty() {
            let word_y = slot.y + (slot.height - word_size.height) * 0.5;
            if slot.cloud {
                draw_panel_icon(
                    canvas,
                    PanelIcon::Cloud,
                    group_x + cloud_icon_px * 0.5,
                    word_y + word_size.height * 0.5,
                    cloud_icon_px,
                    minor(palette.cloud),
                );
            }
            if diff_spans.is_empty() {
                painter.draw(canvas, &slot.word, word_style, word_x, word_y);
            } else {
                painter.draw_colored(
                    canvas,
                    &slot.word,
                    word_style,
                    (word_x, word_y),
                    None,
                    &diff_spans,
                );
            }
        } else {
            let base_gloss_style = text_style(
                10.5 * ts,
                scale,
                FontWeight::REGULAR,
                palette.gloss,
                palette.text_gamma,
            );
            let gloss_h = painter.measure("Ag", &base_gloss_style).height;
            let total_h = word_size.height + gloss_h;
            let top = slot.y + (slot.height - total_h) * 0.5;
            if slot.cloud {
                draw_panel_icon(
                    canvas,
                    PanelIcon::Cloud,
                    group_x + cloud_icon_px * 0.5,
                    top + word_size.height * 0.5,
                    cloud_icon_px,
                    minor(palette.cloud),
                );
            }
            if diff_spans.is_empty() {
                painter.draw(canvas, &slot.word, word_style, word_x, top);
            } else {
                painter.draw_colored(
                    canvas,
                    &slot.word,
                    word_style,
                    (word_x, top),
                    None,
                    &diff_spans,
                );
            }
            let mut gx = slot.x + (slot.width - slot.gloss_width_px) * 0.5;
            let gy = top + word_size.height - 1.0 * scale;
            for (seg_text, tone) in &slot.gloss_segments {
                let color = minor(match tone {
                    GlossTone::Pos | GlossTone::Gloss => palette.gloss,
                    GlossTone::Fresh => palette.fresh,
                    GlossTone::Faint => palette.faint,
                });
                let seg_style = text_style(
                    10.5 * ts,
                    scale,
                    FontWeight::REGULAR,
                    color,
                    palette.text_gamma,
                );
                let seg_w = painter.measure(seg_text, &seg_style).width;
                painter.draw(canvas, seg_text, &seg_style, gx, gy);
                gx += seg_w;
            }
        }
        // 通讯录人名标记：放在候选格右上角内边距处、颜色同译文
        if slot.contact {
            let cx = slot.x + slot.width - contact_mark_px * 0.75;
            let cy = slot.y + contact_mark_px * 0.85;
            draw_panel_icon(
                canvas,
                PanelIcon::User,
                cx,
                cy,
                contact_mark_px,
                minor(palette.gloss),
            );
        }
    }
    canvas.pop_clip();
    if !frame.candidates.is_empty() {
        draw_expand_button(
            canvas,
            painter,
            layout,
            palette,
            candidates_top,
            frame.composing,
        );
    }
    canvas.fill_rect(0.0, strip_bottom - div_h, w, div_h, palette.faint);
}

/// 把差异字节范围铺成首尾相接盖满整段的彩色片段（对齐 `qingjian-render` 差字高亮）。
pub(in crate::surface) fn build_diff_spans(
    len: usize,
    ranges: &[std::ops::Range<usize>],
    plain: Color,
    diff: Color,
) -> Vec<(std::ops::Range<usize>, Color)> {
    let mut spans = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut cursor = 0usize;
    for range in ranges {
        let start = range.start.min(len);
        let end = range.end.min(len);
        if start >= end {
            continue;
        }
        if start > cursor {
            spans.push((cursor..start, plain));
        }
        spans.push((start..end, diff));
        cursor = end;
    }
    if cursor < len {
        spans.push((cursor..len, plain));
    }
    spans
}

/// 组装候选条释义小字分段（词性 + 正文 + 日语汉字振假名），超过 `max_width_px` 时按字截断并补「…」。
pub(in crate::surface) fn build_strip_gloss_segments(
    item: &DisplayCandidate,
    max_width_px: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> (Vec<(String, GlossTone)>, f32) {
    if item.gloss.is_empty() {
        return (Vec::new(), 0.0);
    }
    let mut out = Vec::new();
    let mut room = max_width_px;
    if let Some(pos) = &item.gloss_pos {
        let pos_text = format!("{pos} ");
        room -= measure(&pos_text);
        out.push((pos_text, GlossTone::Pos));
    }
    let body_tone = if item.fresh {
        GlossTone::Fresh
    } else {
        GlossTone::Gloss
    };
    let text = if item.gloss_text.is_empty() {
        item.gloss.as_str()
    } else {
        item.gloss_text.as_str()
    };
    let parts: Vec<(String, GlossTone)> = match item.gloss_reading.as_deref() {
        Some(reading) => qingjian_core::candidate::furigana(text, reading)
            .into_iter()
            .flat_map(|seg| {
                let r = seg.reading.map(|r| (format!("({r})"), GlossTone::Faint));
                std::iter::once((seg.text, body_tone)).chain(r)
            })
            .collect(),
        None => vec![(text.to_owned(), body_tone)],
    };
    out.extend(fit_gloss_parts(parts, room.max(0.0), &mut measure));
    let total_w: f32 = out.iter().map(|(s, _)| measure(s)).sum();
    (out, total_w)
}

pub(in crate::surface) fn fit_gloss_parts(
    parts: Vec<(String, GlossTone)>,
    room: f32,
    width: &mut impl FnMut(&str) -> f32,
) -> Vec<(String, GlossTone)> {
    let whole: String = parts.iter().map(|(text, _)| text.as_str()).collect();
    if width(&whole) <= room {
        return parts;
    }
    let budget = (room - width("…")).max(0.0);
    let mut kept: Vec<(String, GlossTone)> = Vec::new();
    let mut taken = String::new();
    'parts: for (text, tone) in parts {
        let mut piece = String::new();
        for c in text.chars() {
            taken.push(c);
            if width(&taken) > budget {
                if !piece.is_empty() {
                    kept.push((piece, tone));
                }
                break 'parts;
            }
            piece.push(c);
        }
        kept.push((piece, tone));
    }
    match kept.last_mut() {
        Some((last, _)) => last.push('…'),
        None => kept.push(("…".to_owned(), GlossTone::Gloss)),
    }
    kept
}
