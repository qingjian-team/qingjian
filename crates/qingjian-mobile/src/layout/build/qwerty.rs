//! 全键盘。

use crate::layout::build::BOTTOM_HINTS;
use crate::layout::build::MIDDLE_HINTS_EN;
use crate::layout::build::MIDDLE_HINTS_ZH;
use crate::layout::build::TOP_HINTS;
use crate::layout::build::build_qwerty_bottom_row;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::letter_row;
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

pub(in crate::layout) fn build_qwerty(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
) -> Vec<KeySlot> {
    let middle_hints = if metrics.chinese_mode {
        MIDDLE_HINTS_ZH
    } else {
        MIDDLE_HINTS_EN
    };

    let mut row2 = Vec::with_capacity(9);
    row2.push(KeySpec::simple(
        "⇧",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Shift,
    ));
    row2.extend(letter_row("zxcvbnm", BOTTOM_HINTS));
    row2.push(KeySpec::simple(
        "⌫",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Backspace,
    ));

    let bottom = build_qwerty_bottom_row(metrics, spec);
    let rows = vec![
        letter_row("qwertyuiop", TOP_HINTS),
        letter_row("asdfghjkl", middle_hints),
        row2,
        bottom,
    ];
    layout_rows(&rows, width_px, top_px, height_px, scale, false).0
}
