//! 日语罗马音键盘。

use crate::layout::build::BOTTOM_HINTS_JA;
use crate::layout::build::MIDDLE_HINTS_JA;
use crate::layout::build::TOP_HINTS;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::letter_row;
use crate::layout::build::split::{HalfAlign, SplitRow, char_slice, layout_split_rows};
use crate::layout::{KeyAction, KeySlot, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

/// 日语罗马音键盘：二排末尾补长音「ー」，底排用「、」「。」。
pub(in crate::layout) fn build_japanese(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
    is_split: bool,
) -> Vec<KeySlot> {
    if is_split {
        let mut right1 = if spec.split.duplicate_keys {
            letter_row("ghjkl", &char_slice(MIDDLE_HINTS_JA, 4, 9))
        } else {
            letter_row("hjkl", &char_slice(MIDDLE_HINTS_JA, 5, 9))
        };
        right1.push(KeySpec::simple(
            "ー",
            None,
            1.0,
            KeyStyle::Normal,
            true,
            KeyAction::Letter {
                ch: '-',
                flick: None,
            },
        ));

        let mut left2 = Vec::with_capacity(5);
        left2.push(KeySpec::simple(
            "⇧",
            None,
            1.0,
            KeyStyle::Function,
            false,
            KeyAction::Shift,
        ));
        left2.extend(letter_row("zxcv", &char_slice(BOTTOM_HINTS_JA, 0, 4)));

        let right2 = if spec.split.duplicate_keys {
            let mut keys = letter_row("vbnm", &char_slice(BOTTOM_HINTS_JA, 3, 7));
            keys.push(KeySpec::simple(
                "⌫",
                None,
                1.0,
                KeyStyle::Function,
                false,
                KeyAction::Backspace,
            ));
            keys
        } else {
            let mut keys = letter_row("bnm", &char_slice(BOTTOM_HINTS_JA, 4, 7));
            keys.push(KeySpec::simple(
                "⌫",
                None,
                1.5,
                KeyStyle::Function,
                false,
                KeyAction::Backspace,
            ));
            keys
        };

        let mut bottom_left = Vec::with_capacity(4);
        bottom_left.push(KeySpec::simple(
            "!?#",
            None,
            1.25,
            KeyStyle::Function,
            false,
            KeyAction::SwitchMode(KeyboardMode::Symbols),
        ));
        bottom_left.push(KeySpec::simple(
            "123",
            None,
            1.0,
            KeyStyle::Function,
            false,
            KeyAction::SwitchMode(KeyboardMode::Numeric),
        ));
        if metrics.needs_globe_key {
            bottom_left.push(KeySpec::simple(
                "🌐",
                None,
                0.95,
                KeyStyle::Function,
                false,
                KeyAction::Globe,
            ));
        }
        bottom_left.push(KeySpec::simple(
            "、",
            None,
            1.0,
            KeyStyle::Normal,
            true,
            KeyAction::Text("、".to_owned()),
        ));

        let bottom_space =
            KeySpec::simple("青简", None, 1.0, KeyStyle::Normal, false, KeyAction::Space);

        let bottom_right = vec![
            KeySpec::simple(
                "。",
                None,
                1.0,
                KeyStyle::Normal,
                true,
                KeyAction::Text("。".to_owned()),
            ),
            KeySpec::simple(
                spec.language_key_label(),
                spec.language_key_hint(),
                1.0,
                KeyStyle::Function,
                false,
                KeyAction::ToggleLanguage,
            ),
            KeySpec::simple(
                &spec.return_label,
                None,
                1.75,
                KeyStyle::Brand,
                false,
                KeyAction::Return,
            ),
        ];

        let rows = vec![
            SplitRow::Halves {
                left: letter_row("qwert", &char_slice(TOP_HINTS, 0, 5)),
                left_align: HalfAlign::Start,
                right: letter_row("yuiop", &char_slice(TOP_HINTS, 5, 10)),
                right_align: HalfAlign::Start,
            },
            SplitRow::Halves {
                left: letter_row("asdfg", &char_slice(MIDDLE_HINTS_JA, 0, 5)),
                left_align: HalfAlign::Start,
                right: right1,
                right_align: HalfAlign::Start,
            },
            SplitRow::Halves {
                left: left2,
                left_align: HalfAlign::Start,
                right: right2,
                right_align: HalfAlign::End,
            },
            SplitRow::SpanningBottom {
                left: bottom_left,
                space: bottom_space,
                right: bottom_right,
            },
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

    let mut row1 = letter_row("asdfghjkl", MIDDLE_HINTS_JA);
    row1.push(KeySpec::simple(
        "ー",
        None,
        1.0,
        KeyStyle::Normal,
        true,
        KeyAction::Letter {
            ch: '-',
            flick: None,
        },
    ));

    let mut row2 = Vec::with_capacity(9);
    row2.push(KeySpec::simple(
        "⇧",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Shift,
    ));
    row2.extend(letter_row("zxcvbnm", BOTTOM_HINTS_JA));
    row2.push(KeySpec::simple(
        "⌫",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Backspace,
    ));

    let mut bottom = Vec::with_capacity(8);
    bottom.push(KeySpec::simple(
        "!?#",
        None,
        1.25,
        KeyStyle::Function,
        false,
        KeyAction::SwitchMode(KeyboardMode::Symbols),
    ));
    bottom.push(KeySpec::simple(
        "123",
        None,
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::SwitchMode(KeyboardMode::Numeric),
    ));
    if metrics.needs_globe_key {
        bottom.push(KeySpec::simple(
            "🌐",
            None,
            0.95,
            KeyStyle::Function,
            false,
            KeyAction::Globe,
        ));
    }
    bottom.push(KeySpec::simple(
        "、",
        None,
        1.0,
        KeyStyle::Normal,
        true,
        KeyAction::Text("、".to_owned()),
    ));
    let space_weight = if metrics.needs_globe_key { 2.05 } else { 3.0 };
    bottom.push(KeySpec::simple(
        "青简",
        None,
        space_weight,
        KeyStyle::Normal,
        false,
        KeyAction::Space,
    ));
    bottom.push(KeySpec::simple(
        "。",
        None,
        1.0,
        KeyStyle::Normal,
        true,
        KeyAction::Text("。".to_owned()),
    ));
    bottom.push(KeySpec::simple(
        spec.language_key_label(),
        spec.language_key_hint(),
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::ToggleLanguage,
    ));
    bottom.push(KeySpec::simple(
        &spec.return_label,
        None,
        1.75,
        KeyStyle::Brand,
        false,
        KeyAction::Return,
    ));

    let rows = vec![letter_row("qwertyuiop", TOP_HINTS), row1, row2, bottom];
    layout_rows(&rows, width_px, top_px, height_px, scale, false).0
}
