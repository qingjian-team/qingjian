//! 九宫格。

use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::pad_bottom_row::pad_bottom_row;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::keyboard::SIDE_WIDTH_UNITS;
use crate::layout::keyboard::SideBounds;
use crate::layout::keyboard::UNITS_PER_ROW;
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

/// 九宫格非组句时左侧栏缺省标点（全角）。
pub(crate) const NINE_KEY_SIDE_PUNCT_FULL: [&str; 7] = ["，", "。", "？", "！", "、", "：", "…"];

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
    is_split: bool,
) -> (Vec<KeySlot>, Option<SideBounds>) {
    if !metrics.chinese_mode {
        return (
            build_qwerty(width_px, top_px, height_px, scale, metrics, spec, is_split),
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

    let row3 = pad_bottom_row(&metrics, spec);
    let rows = vec![row0, row1, row2, row3];
    layout_rows(&rows, width_px, top_px, height_px, scale, true)
}
