//! 各种布局的键位构建：按行排键、底排与角标提示。

pub(in crate::layout) mod fourteen_key;
pub(in crate::layout) mod japanese;
pub(in crate::layout) mod key_spec;
pub(in crate::layout) mod nine_key;
pub(in crate::layout) mod numeric;
mod pad_bottom_row;
pub(in crate::layout) mod qwerty;
pub(in crate::layout) mod shuangpin;
pub(in crate::layout) mod split;
pub(in crate::layout) mod stroke;
pub(in crate::layout) mod symbols;
pub(in crate::layout) mod zhuyin;

use crate::layout::build::key_spec::KeySpec;
use crate::layout::keyboard::BOTTOM_PADDING_PT;
use crate::layout::keyboard::EDGE_PT;
use crate::layout::keyboard::GAP_X_PT;
use crate::layout::keyboard::GAP_Y_PT;
use crate::layout::keyboard::SIDE_ROWS;
use crate::layout::keyboard::SIDE_WIDTH_UNITS;
use crate::layout::keyboard::SideBounds;
use crate::layout::keyboard::TOP_PADDING_PT;
use crate::layout::keyboard::UNITS_PER_ROW;
use crate::layout::{KeyAction, KeySlot, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

/// 全键盘三排角标提示（与 Android `KeyboardLayout.kt` 保持一致）。
pub(in crate::layout) const TOP_HINTS: &str = "1234567890";

pub(in crate::layout) const MIDDLE_HINTS_ZH: &str = "~!@#%“”*?";

pub(in crate::layout) const MIDDLE_HINTS_EN: &str = "~!@#%'&*?";

pub(in crate::layout) const BOTTOM_HINTS: &str = "()-_:;/";

pub(in crate::layout) const MIDDLE_HINTS_JA: &str = "@#¥_&「」()";

pub(in crate::layout) const BOTTOM_HINTS_JA: &str = "*\"':;!?";

pub(in crate::layout) fn letter_row(chars: &str, hints: &str) -> Vec<KeySpec> {
    chars
        .chars()
        .zip(hints.chars())
        .map(|(ch, hint)| {
            KeySpec::simple(
                ch.to_ascii_uppercase().to_string(),
                Some(hint.to_string()),
                1.0,
                KeyStyle::Normal,
                true,
                KeyAction::Letter {
                    ch,
                    flick: Some(hint.to_string()),
                },
            )
        })
        .collect()
}

pub(in crate::layout) fn layout_rows(
    rows: &[Vec<KeySpec>],
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    has_side: bool,
) -> (Vec<KeySlot>, Option<SideBounds>) {
    let edge = EDGE_PT * scale;
    let gap_x = GAP_X_PT * scale;
    let gap_y = GAP_Y_PT * scale;
    let top_pad = TOP_PADDING_PT * scale;
    let bottom_pad = BOTTOM_PADDING_PT * scale;
    let unit = ((width_px - edge * 2.0) / UNITS_PER_ROW).max(1.0);
    let row_count = rows.len().max(1) as f32;
    let row_h = ((height_px - top_pad - bottom_pad) / row_count).max(28.0 * scale);

    let mut slots = Vec::with_capacity(36);
    let mut id = 0usize;

    for (row_idx, row) in rows.iter().enumerate() {
        let total_weight: f32 = row.iter().map(|spec| spec.weight).sum();
        let mut x = edge
            + unit
                * if has_side && row_idx < SIDE_ROWS {
                    SIDE_WIDTH_UNITS
                } else {
                    (UNITS_PER_ROW - total_weight) * 0.5
                };
        let y = top_px + top_pad + row_idx as f32 * row_h + gap_y * 0.5;
        let h = (row_h - gap_y).max(1.0);
        for spec in row {
            let key_w = spec.weight * unit;
            slots.push(KeySlot {
                id,
                label: spec.label.clone(),
                sub_label: spec.sub_label.clone(),
                top_hint: spec.top_hint.clone(),
                bottom_hint: spec.bottom_hint.clone(),
                style: spec.style,
                popup: spec.popup,
                action: spec.action.clone(),
                x: x + gap_x,
                y,
                width: (key_w - gap_x * 2.0).max(1.0),
                height: h,
            });
            x += key_w;
            id += 1;
        }
    }

    let side_bounds = has_side.then(|| {
        let sx = edge + gap_x;
        let sy = top_px + top_pad + gap_y * 0.5;
        let sw = (SIDE_WIDTH_UNITS * unit - gap_x * 2.0).max(1.0);
        let sh = (SIDE_ROWS as f32 * row_h - gap_y).max(1.0);
        (sx, sy, sw, sh)
    });

    (slots, side_bounds)
}

pub(in crate::layout) fn build_qwerty_bottom_row(
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
) -> Vec<KeySpec> {
    let first = if metrics.chinese_mode {
        KeySpec::simple(
            "符",
            None,
            1.25,
            KeyStyle::Function,
            false,
            KeyAction::OpenSymbolsPanel,
        )
    } else {
        KeySpec::simple(
            "!?#",
            None,
            1.25,
            KeyStyle::Function,
            false,
            KeyAction::SwitchMode(KeyboardMode::Symbols),
        )
    };
    let second = KeySpec::simple(
        "123",
        None,
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::SwitchMode(KeyboardMode::Numeric),
    );
    build_bottom_row_with(first, second, metrics, spec)
}

pub(in crate::layout) fn build_bottom_row_with(
    first: KeySpec,
    second: KeySpec,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
) -> Vec<KeySpec> {
    let lang_label = spec.language_key_label();
    let comma_label = if metrics.chinese_mode && metrics.full_width_punct {
        "，"
    } else {
        ","
    };
    let period_label = if metrics.chinese_mode && metrics.full_width_punct {
        "。"
    } else {
        "."
    };

    let mut row = Vec::with_capacity(8);
    row.push(first);
    row.push(second);
    if metrics.needs_globe_key {
        row.push(KeySpec::simple(
            "🌐",
            None,
            0.95,
            KeyStyle::Function,
            false,
            KeyAction::Globe,
        ));
    }
    row.push(KeySpec::simple(
        comma_label,
        None,
        1.0,
        KeyStyle::Normal,
        true,
        KeyAction::Punct {
            full: '，',
            half: ',',
        },
    ));
    let base_space_weight = if metrics.needs_globe_key { 2.05 } else { 3.0 };
    let space_weight = if spec.show_period_key {
        base_space_weight
    } else {
        base_space_weight + 1.0
    };
    row.push(KeySpec::simple(
        "青简",
        None,
        space_weight,
        KeyStyle::Normal,
        false,
        KeyAction::Space,
    ));
    if spec.show_period_key {
        row.push(KeySpec::simple(
            period_label,
            None,
            1.0,
            KeyStyle::Normal,
            true,
            KeyAction::Punct {
                full: '。',
                half: '.',
            },
        ));
    }
    row.push(KeySpec::simple(
        lang_label,
        spec.language_key_hint(),
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::ToggleLanguage,
    ));
    row.push(KeySpec::simple(
        &spec.return_label,
        None,
        1.75,
        KeyStyle::Brand,
        false,
        KeyAction::Return,
    ));
    row
}
