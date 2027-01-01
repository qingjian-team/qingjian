//! 键区：静态底图、按下的键与单个键帽的绘制。

use crate::gesture::ShiftState;
use crate::layout::{KeyAction, KeySlot, KeyStyle, KeyboardLayout};
use crate::surface::SurfaceFrame;
use crate::surface::icons::{KeyIcon, PanelIcon, draw_key_icon, draw_panel_icon, fill_circle};
use crate::theme::MobilePalette;
use bamboo_slip::{
    Canvas, Color, DirtyRect, FamilyId, FontSpec, FontWeight, TextPainter, TextStyle,
};

pub(in crate::surface) fn text_style(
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

pub(in crate::surface) fn draw_static_base(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    shift: ShiftState,
    shift_as_separator: bool,
    key_text_scale: f32,
) {
    canvas.fill_rect(
        0.0,
        0.0,
        layout.width_px as f32,
        layout.height_px as f32,
        palette.board,
    );
    let chinese = layout.metrics.chinese_mode;
    for key in &layout.keys {
        draw_key(
            canvas,
            painter,
            key,
            layout.scale,
            palette,
            false,
            shift,
            shift_as_separator,
            chinese,
            key_text_scale,
        );
    }
}

pub(in crate::surface) fn draw_pressed_keys(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    frame: &SurfaceFrame<'_>,
    dirty: DirtyRect,
) {
    let chinese = frame.layout.metrics.chinese_mode;
    let shift_as_separator = !frame.preedit.is_empty()
        && frame.language == crate::session::InputLanguage::Chinese
        && matches!(
            frame.layout.mode,
            crate::layout::KeyboardMode::Qwerty | crate::layout::KeyboardMode::Shuangpin
        );
    for &key_id in frame.pressed_keys {
        if let Some(key) = frame.layout.keys.get(key_id) {
            let key_rect = key.dirty_rect(
                frame.layout.scale,
                frame.layout.width_px,
                frame.layout.height_px,
            );
            if dirty.overlaps(key_rect) {
                draw_key(
                    canvas,
                    painter,
                    key,
                    frame.layout.scale,
                    frame.palette,
                    true,
                    frame.shift,
                    shift_as_separator,
                    chinese,
                    frame.key_text_scale,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::surface) fn draw_key(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    key: &KeySlot,
    scale: f32,
    palette: &MobilePalette,
    pressed: bool,
    shift: ShiftState,
    shift_as_separator: bool,
    chinese: bool,
    key_text_scale: f32,
) {
    let radius = palette.key_radius_pt * scale;
    let shadow_offset = scale;
    let is_brand = matches!(key.style, KeyStyle::Brand);
    let shift_sep = shift_as_separator && matches!(key.action, KeyAction::Shift);
    let is_shift_key =
        !shift_sep && matches!(key.action, KeyAction::Shift | KeyAction::SemicolonShift);
    let is_shift_active = is_shift_key && shift.is_upper();

    // 先画 1dp 扁平底影，再画键面
    canvas.fill_round_rect(
        key.x,
        key.y + shadow_offset,
        key.width,
        key.height,
        radius,
        palette.shadow,
    );
    let fill = if is_brand {
        palette.brand
    } else if pressed || is_shift_active {
        palette.pressed
    } else {
        match key.style {
            KeyStyle::Normal => palette.key,
            KeyStyle::Function => palette.function_key,
            KeyStyle::Brand => palette.brand,
        }
    };
    canvas.fill_round_rect(key.x, key.y, key.width, key.height, radius, fill);
    if is_brand && pressed {
        // 品牌色键按下时叠一层 20% 黑
        canvas.fill_round_rect(
            key.x,
            key.y,
            key.width,
            key.height,
            radius,
            Color::rgba(0, 0, 0, 0x33),
        );
    }

    // 锁定大写：右上角一个高亮小圆点（半径 3.5dp，距边 9dp）
    if shift == ShiftState::Locked && is_shift_key {
        fill_circle(
            canvas,
            key.x + key.width - 9.0 * scale,
            key.y + 9.0 * scale,
            3.5 * scale,
            if is_shift_active {
                palette.on_pressed
            } else {
                palette.brand
            },
        );
    }

    let on_highlight = !is_brand && (pressed || is_shift_active);
    let fg = if is_brand {
        palette.on_brand
    } else if on_highlight {
        palette.on_pressed
    } else {
        palette.text
    };
    // 角标、韵母这些小字：高亮底上统一用 `on_pressed_gloss`，平时各用各的颜色
    let minor = |normal: Color| {
        if on_highlight {
            palette.on_pressed_gloss
        } else {
            normal
        }
    };
    let cx = key.x + key.width * 0.5;
    let cy = key.y + key.height * 0.5;

    // 1) 纯矢量功能键图标（Shift / Backspace / 无自定义文案的 Enter / Globe）
    match &key.action {
        KeyAction::Shift if !shift_sep => {
            draw_key_icon(
                canvas,
                KeyIcon::Shift {
                    filled: shift.is_upper(),
                },
                cx,
                cy,
                24.0 * scale,
                fg,
            );
            return;
        }
        KeyAction::Backspace => {
            draw_key_icon(canvas, KeyIcon::Backspace, cx, cy, 24.0 * scale, fg);
            return;
        }
        KeyAction::Return if key.label.is_empty() => {
            draw_key_icon(canvas, KeyIcon::Enter, cx, cy, 24.0 * scale, fg);
            return;
        }
        KeyAction::Globe => {
            draw_panel_icon(canvas, PanelIcon::Globe, cx, cy, 22.0 * scale, fg);
            return;
        }
        _ => {}
    }

    let kts = key_text_scale.clamp(0.75, 1.5);
    let draw_centered = |canvas: &mut Canvas,
                         painter: &mut TextPainter,
                         value: &str,
                         sp: f32,
                         color: Color,
                         x_center: f32,
                         y_center: f32| {
        if value.is_empty() {
            return;
        }
        let scaled_sp = if sp > 11.0 { sp * kts } else { sp };
        let style = text_style(
            scaled_sp,
            scale,
            FontWeight::REGULAR,
            color,
            palette.text_gamma,
        );
        let sz = painter.measure(value, &style);
        painter.draw(
            canvas,
            value,
            &style,
            x_center - sz.width * 0.5,
            y_center - sz.height * 0.5,
        );
    };

    let draw_fitted = |canvas: &mut Canvas,
                       painter: &mut TextPainter,
                       value: &str,
                       sp: f32,
                       color: Color,
                       x_center: f32,
                       y_center: f32,
                       max_w: f32| {
        if value.is_empty() {
            return;
        }
        let base_style = text_style(sp, scale, FontWeight::REGULAR, color, palette.text_gamma);
        let measured = painter.measure(value, &base_style);
        let actual_sp = if measured.width > max_w && measured.width > 0.0 {
            (sp * max_w / measured.width).max(6.0)
        } else {
            sp
        };
        draw_centered(canvas, painter, value, actual_sp, color, x_center, y_center);
    };

    let display_label = if shift_sep {
        "分词".to_owned()
    } else {
        key_display_label(key, shift, chinese)
    };
    let has_sp_hints = key.top_hint.is_some() || key.bottom_hint.is_some();

    match &key.action {
        // 微软双拼兼作大写的 `;`：上方 13dp 小 Shift 图标，中间 19sp `;`，下方 9sp 韵母
        KeyAction::SemicolonShift => {
            draw_key_icon(
                canvas,
                KeyIcon::Shift {
                    filled: shift.is_upper(),
                },
                cx,
                key.y + key.height * 0.22,
                13.0 * scale,
                minor(palette.gloss),
            );
            draw_centered(
                canvas,
                painter,
                &display_label,
                19.0,
                fg,
                cx,
                key.y + key.height * 0.5,
            );
            if let Some(finals) = &key.bottom_hint {
                draw_fitted(
                    canvas,
                    painter,
                    finals,
                    9.0,
                    minor(palette.gloss),
                    cx,
                    key.y + key.height * 0.8,
                    key.width * 0.92,
                );
            }
        }
        // 双拼字母键：上方翘舌声母（品牌色）或角标（gloss），中间 19sp 主字母，下方 9sp 韵母
        KeyAction::Letter { .. } if has_sp_hints => {
            if let Some(init) = &key.top_hint {
                draw_centered(
                    canvas,
                    painter,
                    init,
                    10.0,
                    minor(palette.brand),
                    cx,
                    key.y + key.height * 0.2,
                );
            } else if let Some(hint) = &key.sub_label {
                draw_centered(
                    canvas,
                    painter,
                    hint,
                    10.0,
                    minor(palette.gloss),
                    cx,
                    key.y + key.height * 0.2,
                );
            }
            draw_centered(
                canvas,
                painter,
                &display_label,
                19.0,
                fg,
                cx,
                key.y + key.height * 0.5,
            );
            if let Some(finals) = &key.bottom_hint {
                draw_fitted(
                    canvas,
                    painter,
                    finals,
                    9.0,
                    minor(palette.gloss),
                    cx,
                    key.y + key.height * 0.8,
                    key.width * 0.92,
                );
            }
        }
        // 带角标的字母键与十四键并键：上方 11sp 角标居中，下方 21sp 主字（大字号时向下避让角标）
        KeyAction::Letter { .. } | KeyAction::PairKey { .. } if key.sub_label.is_some() => {
            if let Some(hint) = &key.sub_label {
                draw_centered(
                    canvas,
                    painter,
                    hint,
                    11.0,
                    minor(palette.gloss),
                    cx,
                    key.y + key.height * 0.24,
                );
            }
            let below_hint = 0.6 + (kts - 1.0).max(0.0) * 0.15;
            draw_centered(
                canvas,
                painter,
                &display_label,
                21.0,
                fg,
                cx,
                key.y + key.height * below_hint,
            );
        }
        // 中英切换键：右上角 10sp 目标语言小字，中央 17sp 当前语言主字
        KeyAction::ToggleLanguage => {
            if let Some(hint) = &key.sub_label {
                draw_centered(
                    canvas,
                    painter,
                    hint,
                    10.0,
                    minor(palette.gloss),
                    key.x + key.width * 0.78,
                    key.y + key.height * 0.24,
                );
            }
            draw_centered(canvas, painter, &display_label, 17.0, fg, cx, cy);
        }
        // 九宫格数字键与笔画九键：上方 11sp 数字（faint），下方主字
        KeyAction::NineKeyDigit(_) | KeyAction::StrokeKey { .. } => {
            if let Some(digit) = &key.sub_label {
                draw_centered(
                    canvas,
                    painter,
                    digit,
                    11.0,
                    minor(palette.faint),
                    cx,
                    key.y + key.height * 0.24,
                );
            }
            let main_sp = if matches!(key.action, KeyAction::StrokeKey { .. }) {
                if display_label.chars().count() == 1 {
                    20.0
                } else {
                    16.0
                }
            } else {
                18.0
            };
            let below_hint = 0.6 + (kts - 1.0).max(0.0) * 0.15;
            draw_centered(
                canvas,
                painter,
                &display_label,
                main_sp,
                fg,
                cx,
                key.y + key.height * below_hint,
            );
        }
        // 其余键：按 KeyPainter 精确字号与颜色
        _ => {
            let (sp, color) = match &key.action {
                KeyAction::Letter { .. } => (22.0, fg),
                KeyAction::ZhuyinKey(_) | KeyAction::Text(_) | KeyAction::Punct { .. } => {
                    (20.0, fg)
                }
                KeyAction::Space => (13.0, minor(palette.faint)),
                _ => (15.0, fg),
            };
            if display_label.chars().count() > 1 {
                let target_sp = if sp > 11.0 { sp * kts } else { sp };
                let max_w = (key.width - 4.0 * scale).max(1.0);
                let base_style = text_style(
                    target_sp,
                    scale,
                    FontWeight::REGULAR,
                    color,
                    palette.text_gamma,
                );
                let measured = painter.measure(&display_label, &base_style);
                let (style, sz) = if measured.width > max_w && measured.width > 0.0 {
                    let fitted_sp = (target_sp * max_w / measured.width).max(6.0);
                    let fitted_style = text_style(
                        fitted_sp,
                        scale,
                        FontWeight::REGULAR,
                        color,
                        palette.text_gamma,
                    );
                    let fitted_sz = painter.measure(&display_label, &fitted_style);
                    (fitted_style, fitted_sz)
                } else {
                    (base_style, measured)
                };
                painter.draw(
                    canvas,
                    &display_label,
                    &style,
                    cx - sz.width * 0.5,
                    cy - sz.height * 0.5,
                );
            } else {
                draw_centered(canvas, painter, &display_label, sp, color, cx, cy);
            }
        }
    }
}

pub(in crate::surface) fn key_display_label(
    key: &KeySlot,
    shift: ShiftState,
    chinese: bool,
) -> String {
    match &key.action {
        // 中文键盘字母一律画大写，英文跟着 Shift
        KeyAction::Letter { ch, .. } if ch.is_ascii_alphabetic() => {
            if shift.is_upper() || chinese {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_ascii_lowercase().to_string()
            }
        }
        _ => key.label.clone(),
    }
}
