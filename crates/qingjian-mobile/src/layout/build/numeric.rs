//! 数字键盘。

use crate::layout::build::key_spec::KeySpec;
use crate::layout::build::layout_rows;
use crate::layout::keyboard::SIDE_WIDTH_UNITS;
use crate::layout::keyboard::SideBounds;
use crate::layout::keyboard::UNITS_PER_ROW;
use crate::layout::{KeyAction, KeySlot, KeyStyle, LayoutSpec, SurfaceMetrics};

/// 数字键盘左侧栏常用符号（与安卓 `KeyboardLayout.NUMBER_SIDE` 同值）。
pub(in crate::layout) const NUMERIC_SIDE_SYMBOLS: [&str; 12] =
    ["%", "/", "-", "+", "=", "*", ",", ":", "(", ")", "#", "$"];

pub(in crate::layout) fn build_numeric(
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    metrics: SurfaceMetrics,
    spec: &LayoutSpec,
) -> (Vec<KeySlot>, Option<SideBounds>) {
    let cell_w = (UNITS_PER_ROW - SIDE_WIDTH_UNITS - 1.5) / 3.0;
    let num = |d: &str| {
        KeySpec::simple(
            d,
            None,
            cell_w,
            KeyStyle::Normal,
            true,
            KeyAction::Text(d.to_owned()),
        )
    };

    let row0 = vec![
        num("1"),
        num("2"),
        num("3"),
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
        num("4"),
        num("5"),
        num("6"),
        KeySpec::simple(
            ".",
            None,
            1.5,
            KeyStyle::Normal,
            false,
            KeyAction::Text(".".to_owned()),
        ),
    ];
    let row2 = vec![
        num("7"),
        num("8"),
        num("9"),
        KeySpec::simple(
            "@",
            None,
            1.5,
            KeyStyle::Normal,
            false,
            KeyAction::Text("@".to_owned()),
        ),
    ];

    let mut row3 = Vec::with_capacity(6);
    row3.push(KeySpec::simple(
        "符",
        None,
        SIDE_WIDTH_UNITS,
        KeyStyle::Function,
        false,
        KeyAction::OpenSymbolsPanel,
    ));
    let return_w = if metrics.needs_globe_key {
        (cell_w - 0.5).max(1.2)
    } else {
        cell_w
    };
    row3.push(KeySpec::simple(
        "返回",
        None,
        return_w,
        KeyStyle::Function,
        false,
        KeyAction::ReturnToPrimary,
    ));
    if metrics.needs_globe_key {
        row3.push(KeySpec::simple(
            "🌐",
            None,
            1.0,
            KeyStyle::Function,
            false,
            KeyAction::Globe,
        ));
    }
    row3.push(KeySpec::simple(
        "0",
        None,
        cell_w,
        KeyStyle::Normal,
        true,
        KeyAction::Text("0".to_owned()),
    ));
    let space_w = if metrics.needs_globe_key {
        (cell_w - 0.5).max(1.2)
    } else {
        cell_w
    };
    row3.push(KeySpec::simple(
        "青简",
        None,
        space_w,
        KeyStyle::Normal,
        false,
        KeyAction::Space,
    ));
    row3.push(KeySpec::simple(
        &spec.return_label,
        None,
        SIDE_WIDTH_UNITS,
        KeyStyle::Brand,
        false,
        KeyAction::Return,
    ));

    let rows = vec![row0, row1, row2, row3];
    layout_rows(&rows, width_px, top_px, height_px, scale, true)
}
