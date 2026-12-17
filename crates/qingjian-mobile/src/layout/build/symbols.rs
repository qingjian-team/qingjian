//! 常用符号子页。

use crate::layout::build::build_bottom_row_with;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::{KeyAction, KeySlot, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

/// 常用符号子页：中文与英文各自提供快捷数字与高频符号。
pub(in crate::layout) fn build_symbols(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
) -> Vec<KeySlot> {
    let text_row = |chars: &str| -> Vec<KeySpec> {
        chars
            .chars()
            .map(|ch| {
                KeySpec::simple(
                    ch.to_string(),
                    None,
                    1.0,
                    KeyStyle::Normal,
                    true,
                    KeyAction::Text(ch.to_string()),
                )
            })
            .collect()
    };

    let (row1, mut row2, first_btn, second_btn) = if metrics.chinese_mode {
        let mut r2 = vec![KeySpec::simple(
            "…",
            None,
            1.5,
            KeyStyle::Normal,
            true,
            KeyAction::Text("…".to_owned()),
        )];
        r2.extend(text_row("“”‘’【】—"));
        (
            text_row("、；：？！（）《》～"),
            r2,
            KeySpec::simple(
                "符",
                None,
                1.25,
                KeyStyle::Function,
                false,
                KeyAction::OpenSymbolsPanel,
            ),
            KeySpec::simple(
                "返回",
                None,
                1.0,
                KeyStyle::Function,
                false,
                KeyAction::ReturnToPrimary,
            ),
        )
    } else {
        let mut r2 = vec![KeySpec::simple(
            "更多",
            None,
            1.5,
            KeyStyle::Function,
            false,
            KeyAction::OpenSymbolsPanel,
        )];
        r2.extend(text_row("*\"':;!?"));
        (
            text_row("@#$_&-+()/"),
            r2,
            KeySpec::simple(
                "ABC",
                None,
                1.25,
                KeyStyle::Function,
                false,
                KeyAction::ReturnToPrimary,
            ),
            KeySpec::simple(
                "123",
                None,
                1.0,
                KeyStyle::Function,
                false,
                KeyAction::SwitchMode(KeyboardMode::Numeric),
            ),
        )
    };
    row2.push(KeySpec::simple(
        "⌫",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Backspace,
    ));

    let bottom = build_bottom_row_with(first_btn, second_btn, metrics, spec);
    let rows = vec![text_row("1234567890"), row1, row2, bottom];
    layout_rows(&rows, width_px, top_px, height_px, scale, false).0
}
