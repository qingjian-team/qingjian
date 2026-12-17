//! 剪贴板卡片的排布：尺寸常数、折行与截断、卡片与分组栏位置、代码高亮片段。

use crate::layout::KeyboardLayout;
use crate::panel::chrome::{
    header_left_rect, header_right_icon_rect, header_tab_rects, pill_tab_rects,
};
use crate::panel::clipboard::data::ClipboardData;
use crate::panel::clipboard::draw::clipboard_list_rect;
use crate::panel::rect::PanelRect;
use crate::theme::MobilePalette;
use bamboo_slip::{Color, TextPainter, TextStyle};
use qingjian_core::code::{CodeKind, highlight, looks_like_code};

/// 摘要栏高度（逻辑点，与安卓 `ClipboardPanel.SUMMARY_DP` 同值）。
pub(in crate::panel) const SUMMARY_PT: f32 = 24.0;

/// 常用语底部分组栏高度（逻辑点）。
pub(in crate::panel) const GROUP_BAR_PT: f32 = 40.0;

/// 普通卡片高度（逻辑点）。
pub(in crate::panel) const CARD_BASE_PT: f32 = 44.0;

/// 卡片展开后下方操作条高度（逻辑点）。
pub(in crate::panel) const CARD_ACTIONS_PT: f32 = 34.0;

/// 剪贴板图片缩略图高度（逻辑点，与安卓 `ClipboardPanel.IMAGE_DP` 同值）。
pub(in crate::panel) const CARD_IMAGE_PT: f32 = 96.0;

/// 卡片普通正文字号（逻辑点）。
pub(in crate::panel) const CARD_TEXT_SP: f32 = 15.0;

/// 代码卡片字号（逻辑点）。
pub(in crate::panel) const CARD_CODE_SP: f32 = 13.0;

/// 卡片多行行高倍率。
pub(in crate::panel) const CARD_LINE_HEIGHT_MULT: f32 = 1.25;

/// 卡片上下内边距（逻辑点）。
pub(in crate::panel) const CARD_PAD_Y_PT: f32 = 10.0;

/// 常用语输入码徽标行高度（逻辑点）。
pub(in crate::panel) const CARD_BADGE_ROW_PT: f32 = 22.0;

/// 收起态最大行数 / 字符数。
pub(in crate::panel) const CARD_COLLAPSED_MAX_LINES: usize = 3;

pub(in crate::panel) const CARD_COLLAPSED_MAX_CHARS: usize = 600;

/// 展开态最大行数 / 字符数。
pub(in crate::panel) const CARD_EXPANDED_MAX_LINES: usize = 15;

pub(in crate::panel) const CARD_EXPANDED_MAX_CHARS: usize = 3000;

pub(in crate::panel) fn approx_char_width_pt(ch: char, font_sp: f32, is_code: bool) -> f32 {
    if ch == '\t' {
        return font_sp * 2.0;
    }
    if ch == ' ' {
        return font_sp * if is_code { 0.56 } else { 0.34 };
    }
    if ch.is_ascii() {
        return font_sp * if is_code { 0.60 } else { 0.58 };
    }
    font_sp * 1.04
}

/// 按可用逻辑宽度把卡片正文折成多行（收起最多 3 行、展开最多 15 行；超长在末行补 `…`）。
pub(in crate::panel) fn wrap_card_lines(
    raw: &str,
    max_width_pt: f32,
    font_sp: f32,
    max_lines: usize,
    max_chars: usize,
    is_code: bool,
) -> Vec<String> {
    let limit_w = (max_width_pt * 0.96).max(font_sp * 2.0);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_w = 0.0_f32;
    let mut truncated = false;
    let mut seen_chars = 0usize;

    for ch in raw.chars() {
        if ch == '\r' {
            continue;
        }
        seen_chars += 1;
        if seen_chars > max_chars {
            truncated = true;
            break;
        }
        if ch == '\n' {
            if lines.len() + 1 >= max_lines {
                truncated = true;
                break;
            }
            lines.push(std::mem::take(&mut current));
            current_w = 0.0;
            continue;
        }
        let pushed = if ch == '\t' { ' ' } else { ch };
        let cw = approx_char_width_pt(ch, font_sp, is_code);
        if !current.is_empty() && current_w + cw > limit_w {
            if lines.len() + 1 >= max_lines {
                truncated = true;
                break;
            }
            lines.push(std::mem::take(&mut current));
            current_w = 0.0;
        }
        current.push(pushed);
        current_w += cw;
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    if truncated
        && let Some(last) = lines.last_mut()
        && !last.ends_with('…')
    {
        last.push('…');
    }
    lines
}

pub(in crate::panel) fn clipboard_card_rects(
    layout: &KeyboardLayout,
    data: &ClipboardData,
    showing_phrases: bool,
    group_idx: usize,
    expanded: Option<usize>,
) -> (Vec<(PanelRect, f32)>, f32) {
    let scale = layout.scale;
    let margin = 10.0 * scale;
    let gap = 6.0 * scale;
    let base_h = CARD_BASE_PT * scale;
    let act_h = CARD_ACTIONS_PT * scale;
    let toggle_w = 34.0 * scale;
    let card_w = (layout.width_px as f32 - margin * 2.0).max(1.0);
    let avail_pt = ((card_w - toggle_w - 22.0 * scale).max(20.0 * scale)) / scale;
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
    let mut out = Vec::with_capacity(count);
    let mut y = 4.0 * scale;
    for i in 0..count {
        let is_exp = expanded == Some(i);
        let is_image = !showing_phrases && data.clips[i].image_path.is_some();
        let body_h = if is_image {
            (CARD_IMAGE_PT + CARD_PAD_Y_PT * 2.0) * scale
        } else {
            let (raw_text, has_badge) = if showing_phrases {
                let p = shown_phrases[i];
                (p.text.as_str(), !p.code.is_empty())
            } else {
                (data.clips[i].text.as_str(), false)
            };
            let is_code = !showing_phrases && looks_like_code(raw_text);
            let font_sp = if is_code { CARD_CODE_SP } else { CARD_TEXT_SP };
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
            let line_count =
                wrap_card_lines(raw_text, avail_pt, font_sp, max_lines, max_chars, is_code)
                    .len()
                    .max(1);
            let text_h = line_count as f32 * font_sp * CARD_LINE_HEIGHT_MULT * scale;
            let badge_h = if has_badge {
                CARD_BADGE_ROW_PT * scale
            } else {
                0.0
            };
            (CARD_PAD_Y_PT * 2.0 * scale + badge_h + text_h).max(base_h)
        };
        let h = if is_exp { body_h + act_h } else { body_h };
        out.push((
            PanelRect {
                x: margin,
                y,
                w: card_w,
                h,
            },
            body_h,
        ));
        y += h + gap;
    }
    (out, y)
}

pub(in crate::panel) fn clipboard_header_rects(layout: &KeyboardLayout) -> [PanelRect; 4] {
    let tabs = header_tab_rects(layout, 2, false);
    [
        header_left_rect(layout),
        tabs[0],
        tabs[1],
        header_right_icon_rect(layout),
    ]
}

/// 常用语底部分组栏矩形（供命中测试与横向拖动滚动判定）。
pub fn phrase_group_bar_rect(layout: &KeyboardLayout) -> PanelRect {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let bar_y = layout.height_px as f32 - GROUP_BAR_PT * scale;
    PanelRect {
        x: 6.0 * scale,
        y: bar_y,
        w: (w - 12.0 * scale).max(1.0),
        h: (GROUP_BAR_PT - 4.0) * scale,
    }
}

/// 常用语底部分组栏最大横向滚动偏移（像素）。
pub fn phrase_group_max_scroll(
    layout: &KeyboardLayout,
    groups: &[String],
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> f32 {
    let bounds = phrase_group_bar_rect(layout);
    let labels: Vec<&str> = groups.iter().map(String::as_str).collect();
    pill_tab_rects(painter, bounds, &labels, 0.0, layout.scale, palette).1
}

pub(in crate::panel) fn phrase_group_rects(
    layout: &KeyboardLayout,
    groups: &[String],
    scroll_px: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> Vec<PanelRect> {
    let bounds = phrase_group_bar_rect(layout);
    let labels: Vec<&str> = groups.iter().map(String::as_str).collect();
    pill_tab_rects(painter, bounds, &labels, scroll_px, layout.scale, palette).0
}

pub(in crate::panel) fn clip_to_width(
    painter: &mut TextPainter,
    text: &str,
    style: &TextStyle,
    max_width: f32,
) -> String {
    if painter.measure(text, style).width <= max_width {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        let probe = format!("{out}…");
        if painter.measure(&probe, style).width > max_width {
            out.pop();
            out.push('…');
            return out;
        }
    }
    out
}

/// 返回剪贴板页签中当前可见的图片条目缩略图槽位 `(path, x, y, w, h, clip_top, clip_bottom)`（像素坐标）。
pub fn visible_clipboard_images(
    layout: &KeyboardLayout,
    data: &ClipboardData,
    expanded: Option<usize>,
    scroll_y: f32,
    swipe_index: Option<usize>,
    swipe_offset_px: f32,
) -> Vec<(String, f32, f32, f32, f32, f32, f32)> {
    let scale = layout.scale;
    let list_r = clipboard_list_rect(layout, false);
    let (rects, _) = clipboard_card_rects(layout, data, false, 0, expanded);
    let toggle_w = 34.0 * scale;
    let mut out = Vec::new();
    for (i, &(rect, _body_h)) in rects.iter().enumerate() {
        let Some(path) = data.clips.get(i).and_then(|c| c.image_path.as_ref()) else {
            continue;
        };
        let top = list_r.y + rect.y - scroll_y;
        let bottom = top + rect.h;
        if bottom < list_r.y || top > list_r.y + list_r.h {
            continue;
        }
        let swipe_dx = if swipe_index == Some(i) {
            swipe_offset_px.min(0.0)
        } else {
            0.0
        };
        let draw_x = rect.x + swipe_dx;
        let tx = draw_x + 14.0 * scale;
        let avail = (draw_x + rect.w - toggle_w - 8.0 * scale - tx).max(20.0 * scale);
        let thumb_h = CARD_IMAGE_PT * scale;
        let thumb_y = top + CARD_PAD_Y_PT * scale;
        out.push((
            path.clone(),
            tx,
            thumb_y,
            avail,
            thumb_h,
            list_r.y,
            list_r.y + list_r.h,
        ));
    }
    out
}

/// 按 Core 的代码切分结果拼装全覆盖彩色片段（关键字品牌色、字符串生词色、注释弱化色、数字蓝）。
pub(in crate::panel) fn build_code_spans(
    text: &str,
    palette: &MobilePalette,
) -> Vec<(std::ops::Range<usize>, Color)> {
    let raw = highlight(text);
    if raw.is_empty() {
        return Vec::new();
    }
    let number_color = if palette.dark {
        Color::rgb(0x7F, 0xA8, 0xF0)
    } else {
        Color::rgb(0x2F, 0x6F, 0xDB)
    };
    let len = text.len();
    let mut spans = Vec::with_capacity(raw.len() * 2 + 1);
    let mut cursor = 0usize;
    for span in raw {
        let start = span.range.start.min(len);
        let end = span.range.end.min(len);
        if start >= end || start < cursor {
            continue;
        }
        if start > cursor {
            spans.push((cursor..start, palette.text));
        }
        let color = match span.kind {
            CodeKind::Keyword => palette.brand,
            CodeKind::String => palette.fresh,
            CodeKind::Comment => palette.gloss,
            CodeKind::Number => number_color,
        };
        spans.push((start..end, color));
        cursor = end;
    }
    if cursor < len {
        spans.push((cursor..len, palette.text));
    }
    spans
}
