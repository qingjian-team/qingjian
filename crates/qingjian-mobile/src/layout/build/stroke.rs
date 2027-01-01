//! 笔画键盘：九宫格排五种笔画、通配与分隔，左列空闲时是标点、组字时是高频部首，底排同九宫格。

use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::pad_bottom_row::pad_bottom_row;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::keyboard::{SIDE_WIDTH_UNITS, SideBounds, UNITS_PER_ROW};
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

pub(in crate::layout) fn build_stroke(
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
    let stroke_key = |code: char, digit: char, label: &str, style: KeyStyle| {
        KeySpec::simple(
            label,
            Some(digit.to_string()),
            cell_w,
            style,
            false,
            KeyAction::StrokeKey { code, digit },
        )
    };

    let row0 = vec![
        stroke_key('h', '1', "一", KeyStyle::Normal),
        stroke_key('s', '2', "丨", KeyStyle::Normal),
        stroke_key('p', '3', "丿", KeyStyle::Normal),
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
        stroke_key('n', '4', "丶", KeyStyle::Normal),
        stroke_key('z', '5', "乛", KeyStyle::Normal),
        stroke_key('?', '6', "通配", KeyStyle::Normal),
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
        stroke_key('\'', '7', "分隔", KeyStyle::Function),
        // 键面画光学居中的 `:` / `;`（避免全角中文字体右侧留白导致偏左），点按仍经 `punctuate` 按全半角设置输出 `：` / `；`
        stroke_key(':', '8', ":", KeyStyle::Normal),
        stroke_key(';', '9', ";", KeyStyle::Normal),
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
