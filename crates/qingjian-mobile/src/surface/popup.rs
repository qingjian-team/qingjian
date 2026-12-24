//! 按键气泡与长按选择气泡。

use crate::gesture::{
    ActiveChoicePopup, FlickDir, letter_down_edit_action, letter_down_edit_label,
};
use crate::layout::KeyAction;
use crate::surface::SurfaceFrame;
use crate::surface::key::key_display_label;
use crate::surface::key::text_style;
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

pub(in crate::surface) fn draw_popups(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    frame: &SurfaceFrame<'_>,
) {
    let scale = frame.layout.scale;
    let radius = frame.palette.key_radius_pt * scale;
    let chinese = frame.layout.metrics.chinese_mode;
    for &(key_id, flick_dir) in frame.active_popups {
        let Some(key) = frame.layout.keys.get(key_id) else {
            continue;
        };
        let flicked = flick_dir != FlickDir::None;
        let is_backspace_flick = flicked && matches!(key.action, KeyAction::Backspace);
        let is_nine_key_flick = flicked
            && matches!(
                key.action,
                KeyAction::NineKeyDigit(_) | KeyAction::StrokeKey { .. }
            );
        let down_edit = (flick_dir == FlickDir::Down)
            .then(|| match &key.action {
                KeyAction::Letter { ch, .. } => letter_down_edit_action(*ch),
                _ => None,
            })
            .flatten();
        if !key.popup && !is_backspace_flick && !is_nine_key_flick && down_edit.is_none() {
            continue;
        }
        let (px, py, pw, ph) = key.popup_bounds(scale, frame.layout.width_px as f32);
        // 1dp 底影 + palette.key 面，无硬边描边
        canvas.fill_round_rect(px, py + scale, pw, ph, radius, frame.palette.shadow);
        canvas.fill_round_rect(px, py, pw, ph, radius, frame.palette.key);

        let is_word_bubble = is_backspace_flick || down_edit.is_some();
        let label = if is_backspace_flick {
            match flick_dir {
                FlickDir::Up => "清空".to_owned(),
                FlickDir::Down => "删除整行".to_owned(),
                FlickDir::Left => "删除一词".to_owned(),
                FlickDir::None => String::new(),
            }
        } else if let Some(edit) = down_edit {
            letter_down_edit_label(edit).to_owned()
        } else if let (true, KeyAction::NineKeyDigit(digit)) = (flicked, &key.action) {
            digit.to_string()
        } else if let (true, KeyAction::StrokeKey { digit, .. }) = (flicked, &key.action) {
            digit.to_string()
        } else if flicked {
            key.sub_label
                .clone()
                .unwrap_or_else(|| key_display_label(key, frame.shift, chinese))
        } else {
            key_display_label(key, frame.shift, chinese)
        };
        let kts = frame.key_text_scale.clamp(0.75, 1.5);
        let base_sp = if is_word_bubble {
            if label.chars().count() > 2 {
                13.0
            } else {
                16.0
            }
        } else {
            30.0
        };
        let mut font_sp = base_sp * kts;
        let mut style = text_style(
            font_sp,
            scale,
            FontWeight::REGULAR,
            frame.palette.text,
            frame.palette.text_gamma,
        );
        let mut measured = painter.measure(&label, &style);
        let max_w = (pw - 6.0 * scale).max(1.0);
        if is_word_bubble && measured.width > max_w {
            font_sp *= max_w / measured.width;
            style = text_style(
                font_sp,
                scale,
                FontWeight::REGULAR,
                frame.palette.text,
                frame.palette.text_gamma,
            );
            measured = painter.measure(&label, &style);
        }
        let tx = px + (pw - measured.width) * 0.5;
        let ty = py + (ph - measured.height) * 0.5;
        painter.draw(canvas, &label, &style, tx, ty);
    }
}

/// 测绘选择气泡各选项需要的最小像素宽度（供 `MobileKeyboard` 构造气泡几何）。
pub(crate) fn measure_choice_widths(
    painter: &mut TextPainter,
    items: &[crate::gesture::ChoiceItem],
    palette: &MobilePalette,
    scale: f32,
) -> Vec<f32> {
    let title_style = text_style(
        16.5,
        scale,
        FontWeight(500),
        palette.text,
        palette.text_gamma,
    );
    let note_style = text_style(
        11.0,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let pad = 14.0 * scale;
    items
        .iter()
        .map(|item| {
            let tw = painter.measure(&item.title, &title_style).width;
            let nw = if item.note.is_empty() {
                0.0
            } else {
                painter.measure(&item.note, &note_style).width
            };
            tw.max(nw) + pad * 2.0
        })
        .collect()
}

/// 在顶层绘制自绘长按选择气泡（圆角浮卡 + 1dp 底影 + `pressed` 柔和选中底）。
pub(in crate::surface) fn draw_choice_popup(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    frame: &SurfaceFrame<'_>,
    popup: &ActiveChoicePopup,
) {
    let scale = frame.layout.scale;
    let palette = frame.palette;
    let radius = palette.panel_radius_pt.min(12.0) * scale;
    let item_radius = palette.key_radius_pt.max(8.0) * scale;
    let margin = 6.0 * scale;

    // 1dp 扁平底影 + 表面色圆角卡片
    canvas.fill_round_rect(
        popup.x,
        popup.y + scale,
        popup.width,
        popup.height,
        radius,
        palette.shadow,
    );
    canvas.fill_round_rect(
        popup.x,
        popup.y,
        popup.width,
        (popup.height - scale).max(1.0),
        radius,
        palette.key,
    );

    for (idx, (item, &(start, size))) in popup.items.iter().zip(popup.slots.iter()).enumerate() {
        let selected = popup.highlighted == Some(idx);
        let (rx, ry, rw, rh) = if popup.vertical {
            (
                popup.x + margin,
                popup.y + start,
                (popup.width - margin * 2.0).max(1.0),
                size,
            )
        } else {
            (
                popup.x + start,
                popup.y + margin,
                size,
                (popup.height - margin * 2.0 - scale).max(1.0),
            )
        };
        if selected {
            canvas.fill_round_rect(rx, ry, rw, rh, item_radius, palette.pressed);
        }
        let title_color = if selected {
            palette.on_pressed
        } else if item.fresh {
            palette.fresh
        } else {
            palette.text
        };
        let title_style = text_style(
            17.0,
            scale,
            FontWeight::REGULAR,
            title_color,
            palette.text_gamma,
        );
        let tsz = painter.measure(&item.title, &title_style);
        if item.note.is_empty() {
            painter.draw(
                canvas,
                &item.title,
                &title_style,
                rx + (rw - tsz.width) * 0.5,
                ry + (rh - tsz.height) * 0.5,
            );
        } else {
            let note_color = if selected {
                palette.on_pressed_gloss
            } else {
                palette.gloss
            };
            let note_style = text_style(
                11.5,
                scale,
                FontWeight::REGULAR,
                note_color,
                palette.text_gamma,
            );
            let nsz = painter.measure(&item.note, &note_style);
            let gap = 2.0 * scale;
            let total_h = tsz.height + gap + nsz.height;
            let y0 = ry + (rh - total_h) * 0.5;
            painter.draw(
                canvas,
                &item.title,
                &title_style,
                rx + (rw - tsz.width) * 0.5,
                y0,
            );
            painter.draw(
                canvas,
                &item.note,
                &note_style,
                rx + (rw - nsz.width) * 0.5,
                y0 + tsz.height + gap,
            );
        }
    }
}
