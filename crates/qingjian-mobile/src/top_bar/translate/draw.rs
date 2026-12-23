//! 快捷翻译条自绘渲染（视觉与 Android `TranslateBar.kt` 像素对齐，遵循 `MobilePalette`）。

use bamboo_slip::{Canvas, Color, FontWeight, TextPainter};

use crate::layout::KeyboardLayout;
use crate::panel::chrome::{fitted_style, text_style};
use crate::surface::icons::{PanelIcon, draw_panel_icon};
use crate::theme::MobilePalette;
use crate::top_bar::translate::{
    BUTTON_PT, CLEAR_PT, LANG_PILL_PT, PickingSide, SWAP_WIDTH_PT, TranslateBarState,
    TranslateLanguage,
};

/// 翻译失败状态红字（与 Android `TranslateBar.FAILURE = 0xFFD93B3B` 同值）。
const FAILURE_RED: Color = Color::rgb(0xD9, 0x3B, 0x3B);

/// 快捷翻译条的像素几何（绘制、触摸与无障碍共用）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct TranslateBarGeom {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) cy: f32,
    pub(crate) button_left: f32,
    pub(crate) box_left: f32,
    pub(crate) box_top: f32,
    pub(crate) box_right: f32,
    pub(crate) box_bottom: f32,
    pub(crate) source_left: f32,
    pub(crate) source_right: f32,
    pub(crate) swap_right: f32,
    pub(crate) target_right: f32,
    pub(crate) chip_top: f32,
    pub(crate) chip_bottom: f32,
    pub(crate) text_left: f32,
    pub(crate) clear_cx: f32,
}

impl TranslateBarGeom {
    pub(crate) fn compute(layout: &KeyboardLayout) -> Self {
        let scale = layout.scale;
        let width = layout.width_px as f32;
        let height = layout.top_bar_height_px;
        let cy = height * 0.5;
        let button_w = BUTTON_PT * scale;
        let button_left = (width - button_w).max(0.0);
        let box_left = 10.0 * scale;
        let box_right = button_left.max(box_left + 1.0);
        let half_h = (20.0 * scale).min(height * 0.44);
        let box_top = cy - half_h;
        let box_bottom = cy + half_h;
        let chip_top = box_top + 5.0 * scale;
        let chip_bottom = (box_bottom - 5.0 * scale).max(chip_top + 1.0);
        let lang_w = LANG_PILL_PT * scale;
        let swap_w = SWAP_WIDTH_PT * scale;
        let source_left = box_left + 5.0 * scale;
        let source_right = source_left + lang_w;
        let swap_right = source_right + swap_w;
        let target_right = swap_right + lang_w;
        let text_left = target_right + 8.0 * scale;
        let clear_cx = box_right - CLEAR_PT * scale * 0.5;
        Self {
            width,
            height,
            cy,
            button_left,
            box_left,
            box_top,
            box_right,
            box_bottom,
            source_left,
            source_right,
            swap_right,
            target_right,
            chip_top,
            chip_bottom,
            text_left,
            clear_cx,
        }
    }
}

/// 单行水平窗口裁剪结果：`(显示串, 光标前串, 窗口起始字符下标)`。
pub(crate) fn visible_window(
    painter: &mut TextPainter,
    text: &str,
    caret: usize,
    style: &bamboo_slip::TextStyle,
    room: f32,
) -> (String, String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let caret = caret.min(len);
    let mut start = 0usize;
    let mut end = len;
    let make_label = |from: usize, to: usize| -> String {
        let mut s = String::new();
        if from > 0 {
            s.push('…');
        }
        for &c in &chars[from..to] {
            s.push(c);
        }
        if to < len {
            s.push('…');
        }
        s
    };
    while start < caret && painter.measure(&make_label(start, end), style).width > room {
        start += 1;
    }
    while end > caret && painter.measure(&make_label(start, end), style).width > room {
        end -= 1;
    }
    let shown = make_label(start, end);
    let mut before = String::new();
    if start > 0 {
        before.push('…');
    }
    for &c in &chars[start..caret] {
        before.push(c);
    }
    (shown, before, start)
}

/// 绘制快捷翻译条，并返回 `(drawn_start, drawn_left)` 供点击定位光标复用。
pub(crate) fn draw_translate_bar(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    state: &TranslateBarState,
    composing: &str,
    composing_cursor: usize,
) -> (usize, f32) {
    let scale = layout.scale;
    let geom = TranslateBarGeom::compute(layout);
    if geom.height <= 0.0 || geom.width <= 0.0 {
        return (state.drawn_start, state.drawn_left);
    }

    canvas.fill_rect(0.0, 0.0, geom.width, geom.height, palette.board);
    canvas.fill_round_rect(
        geom.box_left,
        geom.box_top,
        geom.box_right - geom.box_left,
        geom.box_bottom - geom.box_top,
        20.0 * scale,
        palette.key,
    );

    if let Some(mode) = state.picking {
        draw_language_picker(canvas, painter, &geom, palette, state, mode, scale);
        return (state.drawn_start, state.drawn_left);
    }

    let chip_h = geom.chip_bottom - geom.chip_top;
    // 左：[源语] ⇄ [目标语]
    canvas.fill_round_rect(
        geom.source_left,
        geom.chip_top,
        geom.source_right - geom.source_left,
        chip_h,
        15.0 * scale,
        palette.brand,
    );
    let pill_style = text_style(
        14.0,
        scale,
        FontWeight(600),
        palette.on_brand,
        palette.text_gamma,
    );
    draw_centered(
        canvas,
        painter,
        state.source_lang.short(),
        &pill_style,
        (geom.source_left + geom.source_right) * 0.5,
        geom.cy,
    );

    let swap_style = text_style(
        14.5,
        scale,
        FontWeight(600),
        palette.brand,
        palette.text_gamma,
    );
    draw_centered(
        canvas,
        painter,
        "⇄",
        &swap_style,
        (geom.source_right + geom.swap_right) * 0.5,
        geom.cy,
    );

    canvas.fill_round_rect(
        geom.swap_right,
        geom.chip_top,
        geom.target_right - geom.swap_right,
        chip_h,
        15.0 * scale,
        palette.brand,
    );
    draw_centered(
        canvas,
        painter,
        state.target_lang.short(),
        &pill_style,
        (geom.swap_right + geom.target_right) * 0.5,
        geom.cy,
    );

    let (display_text, display_caret, comp_range) = state
        .text
        .display_with_composing(composing, composing_cursor);
    let has_content = !display_text.is_empty();
    let text_right = if has_content {
        geom.clear_cx - CLEAR_PT * scale * 0.5
    } else {
        geom.box_right - 10.0 * scale
    };
    let status_style = text_style(
        12.5,
        scale,
        FontWeight::REGULAR,
        if state.failed {
            FAILURE_RED
        } else {
            palette.gloss
        },
        palette.text_gamma,
    );
    let status_w = state.status.as_deref().map_or(0.0, |s| {
        painter.measure(s, &status_style).width + 8.0 * scale
    });

    let mut drawn_start = 0usize;
    let drawn_left = geom.text_left;

    if !has_content {
        let hint = format!(
            "输入{}/{}",
            state.source_lang.label(),
            state.target_lang.label()
        );
        let hint_style = text_style(
            15.0,
            scale,
            FontWeight::REGULAR,
            palette.faint,
            palette.text_gamma,
        );
        let room = (text_right - geom.text_left - 4.0 * scale).max(1.0);
        let fitted = painter.fit(&hint, &hint_style, room).into_owned();
        let hsz = painter.measure(&fitted, &hint_style);
        painter.draw(
            canvas,
            &fitted,
            &hint_style,
            geom.text_left + 4.0 * scale,
            geom.cy - hsz.height * 0.5,
        );
        draw_caret(canvas, geom.text_left, geom.cy, scale, palette.brand);
    } else {
        let input_style = text_style(
            15.5,
            scale,
            FontWeight::REGULAR,
            palette.text,
            palette.text_gamma,
        );
        let room = (text_right - geom.text_left - status_w - 4.0 * scale).max(16.0 * scale);
        let (shown, before_caret, start) =
            visible_window(painter, &display_text, display_caret, &input_style, room);
        drawn_start = start;
        let sz = painter.measure(&shown, &input_style);
        let ty = geom.cy - sz.height * 0.5;
        canvas.push_clip(
            geom.text_left,
            geom.box_top,
            (text_right - geom.text_left).max(1.0),
            geom.box_bottom - geom.box_top,
            0.0,
        );
        painter.draw(canvas, &shown, &input_style, geom.text_left, ty);
        // 组句中的拼音下划线
        if let Some((cs, ce)) = comp_range {
            let lead = usize::from(start > 0);
            let shown_chars: Vec<char> = shown.chars().collect();
            let s_idx = cs
                .saturating_sub(start)
                .saturating_add(lead)
                .min(shown_chars.len());
            let e_idx = ce
                .saturating_sub(start)
                .saturating_add(lead)
                .min(shown_chars.len());
            if s_idx < e_idx {
                let pre: String = shown_chars[..s_idx].iter().collect();
                let end_s: String = shown_chars[..e_idx].iter().collect();
                let x0 = painter.measure(&pre, &input_style).width;
                let x1 = painter.measure(&end_s, &input_style).width;
                let ul_h = (1.25 * scale).max(1.0);
                canvas.fill_rect(
                    geom.text_left + x0,
                    ty + sz.height - ul_h,
                    (x1 - x0).max(1.0),
                    ul_h,
                    palette.brand,
                );
            }
        }
        let caret_x = geom.text_left + painter.measure(&before_caret, &input_style).width + scale;
        draw_caret(
            canvas,
            caret_x.min(text_right - status_w),
            geom.cy,
            scale,
            palette.brand,
        );
        if let Some(status) = state.status.as_deref() {
            let ssz = painter.measure(status, &status_style);
            painter.draw(
                canvas,
                status,
                &status_style,
                text_right - status_w + 4.0 * scale,
                geom.cy - ssz.height * 0.5,
            );
        }
        canvas.pop_clip();
        draw_panel_icon(
            canvas,
            PanelIcon::Clear,
            geom.clear_cx,
            geom.cy,
            20.0 * scale,
            palette.gloss,
        );
    }

    // 右侧动作文字：空时「取消」，非空时「确定」
    let btn_label = if state.text.is_empty() && composing.is_empty() {
        "取消"
    } else {
        "确定"
    };
    let btn_style = text_style(
        16.0,
        scale,
        FontWeight(600),
        palette.text,
        palette.text_gamma,
    );
    draw_centered(
        canvas,
        painter,
        btn_label,
        &btn_style,
        geom.button_left + BUTTON_PT * scale * 0.5,
        geom.cy,
    );

    (drawn_start, drawn_left)
}

fn draw_language_picker(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    geom: &TranslateBarGeom,
    palette: &MobilePalette,
    state: &TranslateBarState,
    mode: PickingSide,
    scale: f32,
) {
    let (current, other) = match mode {
        PickingSide::Source => (state.source_lang, state.target_lang),
        PickingSide::Target => (state.target_lang, state.source_lang),
    };
    let pad = 4.0 * scale;
    let inner_left = geom.box_left + pad;
    let slot_w = (geom.box_right - geom.box_left - pad * 2.0) / TranslateLanguage::ALL.len() as f32;
    let gap = 2.0 * scale;
    let slot_top = geom.box_top + 5.0 * scale;
    let slot_h = (geom.box_bottom - geom.box_top - 10.0 * scale).max(1.0);

    for (index, lang) in TranslateLanguage::ALL.into_iter().enumerate() {
        let rx = inner_left + slot_w * index as f32 + gap;
        let rw = (slot_w - gap * 2.0).max(1.0);
        let max_w = (rw - 4.0 * scale).max(1.0);
        if lang == current {
            canvas.fill_round_rect(rx, slot_top, rw, slot_h, 14.0 * scale, palette.brand);
            let st = fitted_style(
                painter,
                lang.label(),
                13.0,
                max_w,
                scale,
                FontWeight(600),
                palette.on_brand,
                palette.text_gamma,
            );
            draw_centered(canvas, painter, lang.label(), &st, rx + rw * 0.5, geom.cy);
        } else {
            if lang == other {
                canvas.fill_round_rect(rx, slot_top, rw, slot_h, 14.0 * scale, palette.pressed);
            }
            let st = fitted_style(
                painter,
                lang.label(),
                13.0,
                max_w,
                scale,
                FontWeight::REGULAR,
                if lang == other {
                    palette.on_pressed
                } else {
                    palette.text
                },
                palette.text_gamma,
            );
            draw_centered(canvas, painter, lang.label(), &st, rx + rw * 0.5, geom.cy);
        }
    }

    let back_style = text_style(
        15.5,
        scale,
        FontWeight(600),
        palette.text,
        palette.text_gamma,
    );
    draw_centered(
        canvas,
        painter,
        "返回",
        &back_style,
        geom.button_left + BUTTON_PT * scale * 0.5,
        geom.cy,
    );
}

fn draw_caret(canvas: &mut Canvas, x: f32, cy: f32, scale: f32, color: Color) {
    canvas.fill_rect(
        x,
        cy - 10.0 * scale,
        (1.5 * scale).max(1.0),
        20.0 * scale,
        color,
    );
}

fn draw_centered(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    text: &str,
    style: &bamboo_slip::TextStyle,
    cx: f32,
    cy: f32,
) {
    let sz = painter.measure(text, style);
    painter.draw(
        canvas,
        text,
        style,
        cx - sz.width * 0.5,
        cy - sz.height * 0.5,
    );
}
