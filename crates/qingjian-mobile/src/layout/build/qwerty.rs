//! 全键盘。

use crate::layout::build::BOTTOM_HINTS;
use crate::layout::build::MIDDLE_HINTS_EN;
use crate::layout::build::MIDDLE_HINTS_ZH;
use crate::layout::build::TOP_HINTS;
use crate::layout::build::build_qwerty_bottom_row;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::letter_row;
use crate::layout::build::split::{
    HalfAlign, SPLIT_INWARD_KEY_WEIGHT, SPLIT_INWARD_MODIFIER_WEIGHT,
    SPLIT_NO_DUP_BACKSPACE_WEIGHT, SPLIT_NO_DUP_KEY_WEIGHT, SplitRow, char_slice,
    layout_split_rows, with_weight,
};
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

pub(in crate::layout) fn build_qwerty(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
    is_split: bool,
) -> Vec<KeySlot> {
    let middle_hints = if metrics.chinese_mode {
        MIDDLE_HINTS_ZH
    } else {
        MIDDLE_HINTS_EN
    };

    if is_split {
        let (right1, right1_align) = if spec.split.duplicate_keys {
            (
                letter_row("ghjkl", &char_slice(middle_hints, 4, 9)),
                HalfAlign::Inward,
            )
        } else {
            (
                with_weight(
                    letter_row("hjkl", &char_slice(middle_hints, 5, 9)),
                    SPLIT_NO_DUP_KEY_WEIGHT,
                ),
                HalfAlign::Start,
            )
        };

        let mut left2 = Vec::with_capacity(5);
        left2.push(KeySpec::simple(
            "⇧",
            None,
            SPLIT_INWARD_MODIFIER_WEIGHT,
            KeyStyle::Function,
            false,
            KeyAction::Shift,
        ));
        left2.extend(with_weight(
            letter_row("zxcv", &char_slice(BOTTOM_HINTS, 0, 4)),
            SPLIT_INWARD_KEY_WEIGHT,
        ));

        let right2 = if spec.split.duplicate_keys {
            let mut keys = with_weight(
                letter_row("vbnm", &char_slice(BOTTOM_HINTS, 3, 7)),
                SPLIT_INWARD_KEY_WEIGHT,
            );
            keys.push(KeySpec::simple(
                "⌫",
                None,
                SPLIT_INWARD_MODIFIER_WEIGHT,
                KeyStyle::Function,
                false,
                KeyAction::Backspace,
            ));
            keys
        } else {
            let mut keys = with_weight(
                letter_row("bnm", &char_slice(BOTTOM_HINTS, 4, 7)),
                SPLIT_NO_DUP_KEY_WEIGHT,
            );
            keys.push(KeySpec::simple(
                "⌫",
                None,
                SPLIT_NO_DUP_BACKSPACE_WEIGHT,
                KeyStyle::Function,
                false,
                KeyAction::Backspace,
            ));
            keys
        };

        let rows = vec![
            SplitRow::Halves {
                left: letter_row("qwert", &char_slice(TOP_HINTS, 0, 5)),
                left_align: HalfAlign::Start,
                right: letter_row("yuiop", &char_slice(TOP_HINTS, 5, 10)),
                right_align: HalfAlign::Start,
            },
            SplitRow::Halves {
                left: letter_row("asdfg", &char_slice(middle_hints, 0, 5)),
                left_align: HalfAlign::Inward,
                right: right1,
                right_align: right1_align,
            },
            SplitRow::Halves {
                left: left2,
                left_align: HalfAlign::Start,
                right: right2,
                right_align: HalfAlign::Start,
            },
            SplitRow::spanning_from_row(build_qwerty_bottom_row(metrics, spec)),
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
