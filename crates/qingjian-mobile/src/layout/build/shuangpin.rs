//! 双拼键盘。

use crate::layout::build::BOTTOM_HINTS;
use crate::layout::build::MIDDLE_HINTS_ZH;
use crate::layout::build::TOP_HINTS;
use crate::layout::build::build_qwerty_bottom_row;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::qwerty::build_qwerty;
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
) -> Vec<KeySlot> {
    if !metrics.chinese_mode {
        return build_qwerty(width_px, top_px, height_px, scale, metrics, spec);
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
