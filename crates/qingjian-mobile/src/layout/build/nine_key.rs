//! 九宫格。

use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::keyboard::SIDE_WIDTH_UNITS;
use crate::layout::keyboard::SideBounds;
use crate::layout::keyboard::UNITS_PER_ROW;
use crate::layout::{KeyAction, KeySlot, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

/// 九宫格非组句时左侧栏缺省标点（全角）。
pub(in crate::layout) const NINE_KEY_SIDE_PUNCT_FULL: [&str; 7] =
    ["，", "。", "？", "！", "、", "：", "…"];

/// 九宫格非组句时左侧栏缺省标点（半角）。
pub(in crate::layout) const NINE_KEY_SIDE_PUNCT_HALF: [&str; 7] =
    [",", ".", "?", "!", "、", ":", "…"];

pub(in crate::layout) fn build_nine_key(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
) -> (Vec<KeySlot>, Option<SideBounds>) {
    if !metrics.chinese_mode {
        return (
            build_qwerty(width_px, top_px, height_px, scale, metrics, spec),
            None,
        );
    }
    let cell_w = (UNITS_PER_ROW - SIDE_WIDTH_UNITS - 1.5) / 3.0;
    let digit = |d: char, label: &str| {
        KeySpec::simple(
            label,
            Some(d.to_string()),
            cell_w,
            // 九宫格「1 分词」在 Kotlin Key.kt 中属于功能键底色
            if d == '1' {
                KeyStyle::Function
            } else {
                KeyStyle::Normal
            },
            false,
            KeyAction::NineKeyDigit(d),
        )
    };

    let row0 = vec![
        digit('1', "分词"),
        digit('2', "ABC"),
        digit('3', "DEF"),
        KeySpec::simple(
            "⌫",
            None,
            1.5,
            KeyStyle::Function,
            false,
            KeyAction::Backspace,
        ),
    ];
    let row1 = vec![
        digit('4', "GHI"),
        digit('5', "JKL"),
        digit('6', "MNO"),
        KeySpec::simple(
            "重输",
            None,
            1.5,
            KeyStyle::Function,
            false,
            KeyAction::Clear,
        ),
    ];
    let row2 = vec![
        digit('7', "PQRS"),
        digit('8', "TUV"),
        digit('9', "WXYZ"),
        KeySpec::simple(
            "0",
            None,
            1.5,
            KeyStyle::Normal,
            false,
            KeyAction::Text("0".to_owned()),
        ),
    ];

    let mut row3 = Vec::with_capacity(6);
    row3.push(KeySpec::simple(
        "符",
        None,
        1.25,
        KeyStyle::Function,
        false,
        KeyAction::OpenSymbolsPanel,
    ));
    row3.push(KeySpec::simple(
        "123",
        None,
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::SwitchMode(KeyboardMode::Numeric),
    ));
    if metrics.needs_globe_key {
        row3.push(KeySpec::simple(
            "🌐",
            None,
            0.95,
            KeyStyle::Function,
            false,
            KeyAction::Globe,
        ));
    }
    let space_w = if metrics.needs_globe_key { 4.05 } else { 5.0 };
    row3.push(KeySpec::simple(
        "青简",
        None,
        space_w,
        KeyStyle::Normal,
        false,
        KeyAction::Space,
    ));
    row3.push(KeySpec::simple(
        spec.language_key_label(),
        spec.language_key_hint(),
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::ToggleLanguage,
    ));
    row3.push(KeySpec::simple(
        &spec.return_label,
        None,
        1.75,
        KeyStyle::Brand,
        false,
        KeyAction::Return,
    ));

    let rows = vec![row0, row1, row2, row3];
    layout_rows(&rows, width_px, top_px, height_px, scale, true)
}
