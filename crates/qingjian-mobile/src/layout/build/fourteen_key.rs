//! 十四键。

use crate::layout::build::build_qwerty_bottom_row;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

/// 十四键末排并键宽（与安卓 `KeyboardLayout.PAIR_BOTTOM_WIDTH` 同值）。
pub(in crate::layout) const PAIR_BOTTOM_WIDTH: f32 = 7.0 / 3.65;

/// 十四键末排单字母 M 的相对宽度系数（与安卓 `PAIR_SINGLE` 同值）。
pub(in crate::layout) const PAIR_SINGLE: f32 = 0.65;

pub(in crate::layout) fn build_fourteen_key(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
    is_split: bool,
) -> Vec<KeySlot> {
    if !metrics.chinese_mode {
        return build_qwerty(width_px, top_px, height_px, scale, metrics, spec, is_split);
    }

    let pair_row = |pairs: &[&str], hints: &str, weight: f32, single_w: f32| -> Vec<KeySpec> {
        pairs
            .iter()
            .zip(hints.chars())
            .map(|(letters, hint)| {
                let code = letters.chars().next().unwrap_or('a').to_ascii_uppercase();
                let w = if letters.len() == 1 { single_w } else { weight };
                let label = letters
                    .to_ascii_uppercase()
                    .chars()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                KeySpec::simple(
                    label,
                    Some(hint.to_string()),
                    w,
                    KeyStyle::Normal,
                    true,
                    KeyAction::PairKey {
                        code,
                        flick: Some(hint.to_string()),
                    },
                )
            })
            .collect()
    };

    let row0 = pair_row(&["qw", "er", "ty", "ui", "op"], "12345", 2.0, 2.0);
    let row1 = pair_row(&["as", "df", "gh", "jk", "l"], "67890", 2.0, 2.0);
    let mut row2 = Vec::with_capacity(6);
    row2.push(KeySpec::simple(
        "分词",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Separator,
    ));
    row2.extend(pair_row(
        &["zx", "cv", "bn", "m"],
        "~!@?",
        PAIR_BOTTOM_WIDTH,
        PAIR_BOTTOM_WIDTH * PAIR_SINGLE,
    ));
    row2.push(KeySpec::simple(
        "⌫",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Backspace,
    ));

    let rows = vec![row0, row1, row2, build_qwerty_bottom_row(metrics, spec)];
    layout_rows(&rows, width_px, top_px, height_px, scale, false).0
}
