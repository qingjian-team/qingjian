//! 双拼键盘。

use crate::layout::build::BOTTOM_HINTS;
use crate::layout::build::MIDDLE_HINTS_ZH;
use crate::layout::build::TOP_HINTS;
use crate::layout::build::build_qwerty_bottom_row;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::build::split::{
    HalfAlign, SPLIT_INWARD_KEY_WEIGHT, SPLIT_INWARD_MODIFIER_WEIGHT,
    SPLIT_NO_DUP_BACKSPACE_WEIGHT, SPLIT_NO_DUP_KEY_WEIGHT, SplitRow, char_slice,
    layout_split_rows, with_weight,
};
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};
use qingjian_core::ShuangpinLayout;

#[allow(clippy::too_many_arguments)]
pub(in crate::layout) fn build_shuangpin(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    layout: &ShuangpinLayout,
    show_hints: bool,
    spec: &LayoutSpec,
    is_split: bool,
) -> Vec<KeySlot> {
    if !metrics.chinese_mode {
        return build_qwerty(width_px, top_px, height_px, scale, metrics, spec, is_split);
    }

    let make_sp_key = |ch: char, hint: Option<char>, weight: f32, action: KeyAction| {
        let (top_hint, bottom_hint) = if show_hints {
            let initial = layout
                .initial(ch)
                .filter(|init| init.len() > 1)
                .map(str::to_owned);
            let finals = layout.finals(ch);
            let bottom = (!finals.is_empty()).then(|| finals.join(" "));
            (initial, bottom)
        } else {
            (None, None)
        };
        let label = if ch == ';' {
            ";".to_owned()
        } else {
            ch.to_ascii_uppercase().to_string()
        };
        KeySpec {
            label,
            sub_label: hint.map(|h| h.to_string()),
            top_hint,
            bottom_hint,
            weight,
            style: if matches!(action, KeyAction::SemicolonShift) {
                KeyStyle::Function
            } else {
                KeyStyle::Normal
            },
            popup: true,
            action,
        }
    };

    let sp_row = |chars: &str, hints: &str| -> Vec<KeySpec> {
        let hint_chars: Vec<char> = hints.chars().collect();
        chars
            .chars()
            .enumerate()
            .map(|(i, ch)| {
                let hint = hint_chars.get(i).copied();
                make_sp_key(
                    ch,
                    hint,
                    1.0,
                    KeyAction::Letter {
                        ch,
                        flick: hint.map(|h| h.to_string()),
                    },
                )
            })
            .collect()
    };

    let uses_semicolon = layout.uses_semicolon();
    let microsoft = layout.key() == "microsoft";

    if is_split {
        let semicolon_middle = uses_semicolon && !microsoft;
        let middle_hints_full = if semicolon_middle {
            format!("{MIDDLE_HINTS_ZH}：")
        } else {
            MIDDLE_HINTS_ZH.to_owned()
        };
        let left1_align = if semicolon_middle {
            HalfAlign::Start
        } else {
            HalfAlign::Inward
        };
        let (right1, right1_align) = match (semicolon_middle, spec.split.duplicate_keys) {
            (true, true) => (
                sp_row("ghjkl;", &char_slice(&middle_hints_full, 4, 10)),
                HalfAlign::Start,
            ),
            (true, false) => (
                sp_row("hjkl;", &char_slice(&middle_hints_full, 5, 10)),
                HalfAlign::Start,
            ),
            (false, true) => (
                sp_row("ghjkl", &char_slice(&middle_hints_full, 4, 9)),
                HalfAlign::Inward,
            ),
            (false, false) => (
                with_weight(
                    sp_row("hjkl", &char_slice(&middle_hints_full, 5, 9)),
                    SPLIT_NO_DUP_KEY_WEIGHT,
                ),
                HalfAlign::Start,
            ),
        };

        let shift_key = if uses_semicolon && microsoft {
            make_sp_key(
                ';',
                Some('⇧'),
                SPLIT_INWARD_MODIFIER_WEIGHT,
                KeyAction::SemicolonShift,
            )
        } else {
            KeySpec::simple(
                "⇧",
                None,
                SPLIT_INWARD_MODIFIER_WEIGHT,
                KeyStyle::Function,
                false,
                KeyAction::Shift,
            )
        };
        let mut left2 = Vec::with_capacity(5);
        left2.push(shift_key);
        left2.extend(with_weight(
            sp_row("zxcv", &char_slice(BOTTOM_HINTS, 0, 4)),
            SPLIT_INWARD_KEY_WEIGHT,
        ));

        let right2 = if spec.split.duplicate_keys {
            let mut keys = with_weight(
                sp_row("vbnm", &char_slice(BOTTOM_HINTS, 3, 7)),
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
                sp_row("bnm", &char_slice(BOTTOM_HINTS, 4, 7)),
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
                left: sp_row("qwert", &char_slice(TOP_HINTS, 0, 5)),
                left_align: HalfAlign::Start,
                right: sp_row("yuiop", &char_slice(TOP_HINTS, 5, 10)),
                right_align: HalfAlign::Start,
            },
            SplitRow::Halves {
                left: sp_row("asdfg", &char_slice(&middle_hints_full, 0, 5)),
                left_align: left1_align,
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

    let (middle_chars, middle_hints) = if uses_semicolon && !microsoft {
        ("asdfghjkl;", format!("{MIDDLE_HINTS_ZH}："))
    } else {
        ("asdfghjkl", MIDDLE_HINTS_ZH.to_owned())
    };
    let shift_key = if uses_semicolon && microsoft {
        make_sp_key(';', Some('⇧'), 1.5, KeyAction::SemicolonShift)
    } else {
        KeySpec::simple("⇧", None, 1.5, KeyStyle::Function, false, KeyAction::Shift)
    };

    let mut row2 = Vec::with_capacity(9);
    row2.push(shift_key);
    row2.extend(sp_row("zxcvbnm", BOTTOM_HINTS));
    row2.push(KeySpec::simple(
        "⌫",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Backspace,
    ));

    let rows = vec![
        sp_row("qwertyuiop", TOP_HINTS),
        sp_row(middle_chars, &middle_hints),
        row2,
        build_qwerty_bottom_row(metrics, spec),
    ];
    layout_rows(&rows, width_px, top_px, height_px, scale, false).0
}
