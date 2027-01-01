//! 注音大千键盘。

use crate::layout::build::build_qwerty_bottom_row;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::build::qwerty::build_qwerty;
use crate::layout::keyboard::UNITS_PER_ROW;
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

/// 注音大千末排单键宽（与安卓 `ZHUYIN_BOTTOM_WIDTH` 同值）。
pub(in crate::layout) const ZHUYIN_BOTTOM_WIDTH: f32 = 0.85;

/// 注音大千四排键码与注音符号表（与安卓 `KeyboardLayout.ZHUYIN_ROWS` 同值）。
pub(in crate::layout) const ZHUYIN_ROWS: [(&str, &str); 4] = [
    ("1234567890-", "ㄅㄉˇˋㄓˊ˙ㄚㄞㄢㄦ"),
    ("qwertyuiop", "ㄆㄊㄍㄐㄔㄗㄧㄛㄟㄣ"),
    ("asdfghjkl;", "ㄇㄋㄎㄑㄕㄘㄨㄜㄠㄤ"),
    ("zxcvbnm,./", "ㄈㄌㄏㄒㄖㄙㄩㄝㄡㄥ"),
];

pub(in crate::layout) fn build_zhuyin(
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

    let zhuyin_row = |codes: &str, symbols: &str, weight: f32| -> Vec<KeySpec> {
        codes
            .chars()
            .zip(symbols.chars())
            .map(|(code, symbol)| {
                KeySpec::simple(
                    symbol.to_string(),
                    None,
                    weight,
                    KeyStyle::Normal,
                    true,
                    KeyAction::ZhuyinKey(code),
                )
            })
            .collect()
    };

    let row0 = zhuyin_row(
        ZHUYIN_ROWS[0].0,
        ZHUYIN_ROWS[0].1,
        UNITS_PER_ROW / ZHUYIN_ROWS[0].0.len() as f32,
    );
    let row1 = zhuyin_row(ZHUYIN_ROWS[1].0, ZHUYIN_ROWS[1].1, 1.0);
    let row2 = zhuyin_row(ZHUYIN_ROWS[2].0, ZHUYIN_ROWS[2].1, 1.0);
    let mut row3 = zhuyin_row(ZHUYIN_ROWS[3].0, ZHUYIN_ROWS[3].1, ZHUYIN_BOTTOM_WIDTH);
    row3.push(KeySpec::simple(
        "⌫",
        None,
        1.5,
        KeyStyle::Function,
        false,
        KeyAction::Backspace,
    ));

    let rows = vec![
        row0,
        row1,
        row2,
        row3,
        build_qwerty_bottom_row(metrics, spec),
    ];
    layout_rows(&rows, width_px, top_px, height_px, scale, false).0
}
