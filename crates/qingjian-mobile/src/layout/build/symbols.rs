//! 常用符号子页。

use crate::layout::build::build_bottom_row_with;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::split::{
    HalfAlign, SPLIT_INWARD_KEY_WEIGHT, SPLIT_INWARD_MODIFIER_WEIGHT, SplitRow, layout_split_rows,
    with_weight,
};
use crate::layout::{KeyAction, KeySlot, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

/// 常用符号子页：中文与英文各自提供快捷数字与高频符号。
pub(in crate::layout) fn build_symbols(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
    is_split: bool,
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

    if is_split {
        let (left1, right1, left2, right2, first_btn, second_btn) = if metrics.chinese_mode {
            let mut l2 = vec![KeySpec::simple(
                "…",
                None,
                1.0,
                KeyStyle::Normal,
                true,
                KeyAction::Text("…".to_owned()),
            )];
            l2.extend(text_row("“”‘’"));
            let mut r2 = text_row("【】—");
            r2.push(KeySpec::simple(
                "⌫",
                None,
                2.0,
                KeyStyle::Function,
                false,
                KeyAction::Backspace,
            ));
            (
                text_row("、；：？！"),
                text_row("（）《》～"),
                l2,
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
            let mut l2 = vec![KeySpec::simple(
                "更多",
                None,
                1.25,
                KeyStyle::Function,
                false,
                KeyAction::OpenSymbolsPanel,
            )];
            l2.extend(with_weight(text_row("*\"'"), 1.25));
            let mut r2 = with_weight(text_row(":;!?"), SPLIT_INWARD_KEY_WEIGHT);
            r2.push(KeySpec::simple(
                "⌫",
                None,
                SPLIT_INWARD_MODIFIER_WEIGHT,
                KeyStyle::Function,
                false,
                KeyAction::Backspace,
            ));
            (
                text_row("@#$_&"),
                text_row("-+()/"),
                l2,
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

        let rows = vec![
            SplitRow::Halves {
                left: text_row("12345"),
                left_align: HalfAlign::Start,
                right: text_row("67890"),
                right_align: HalfAlign::Start,
            },
            SplitRow::Halves {
                left: left1,
                left_align: HalfAlign::Start,
                right: right1,
                right_align: HalfAlign::Start,
            },
            SplitRow::Halves {
                left: left2,
                left_align: HalfAlign::Start,
                right: right2,
                right_align: HalfAlign::Start,
            },
            SplitRow::spanning_from_row(build_bottom_row_with(
                first_btn, second_btn, metrics, spec,
            )),
        ];
        return layout_split_rows(
            &rows,
            width_px,
            top_px,
            height_px,
            scale,
            spec.split.clamped_gap_percent(),
        );
    }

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
