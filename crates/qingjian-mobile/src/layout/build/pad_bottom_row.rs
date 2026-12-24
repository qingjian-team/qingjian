//! 数字键盘式布局（九宫格、笔画）共用的底排：符号、数字、地球键、空格、中英、回车。

use crate::layout::build::key_spec::KeySpec;
use crate::layout::{KeyAction, KeyStyle, KeyboardMode, LayoutSpec, SurfaceMetrics};

pub(super) fn pad_bottom_row(metrics: &SurfaceMetrics, spec: &LayoutSpec) -> Vec<KeySpec> {
    let mut row = Vec::with_capacity(6);
    row.push(KeySpec::simple(
        "符",
        None,
        1.25,
        KeyStyle::Function,
        false,
        KeyAction::OpenSymbolsPanel,
    ));
    row.push(KeySpec::simple(
        "123",
        None,
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::SwitchMode(KeyboardMode::Numeric),
    ));
    if metrics.needs_globe_key {
        row.push(KeySpec::simple(
            "🌐",
            None,
            0.95,
            KeyStyle::Function,
            false,
            KeyAction::Globe,
        ));
    }
    let space_w = if metrics.needs_globe_key { 4.05 } else { 5.0 };
    row.push(KeySpec::simple(
        "青简",
        None,
        space_w,
        KeyStyle::Normal,
        false,
        KeyAction::Space,
    ));
    row.push(KeySpec::simple(
        spec.language_key_label(),
        spec.language_key_hint(),
        1.0,
        KeyStyle::Function,
        false,
        KeyAction::ToggleLanguage,
    ));
    row.push(KeySpec::simple(
        &spec.return_label,
        None,
        1.75,
        KeyStyle::Brand,
        false,
        KeyAction::Return,
    ));
    row
}
