//! 分体键盘配置、布局适用判断与水平几何度量。

mod config;
mod mode;

pub use config::{
    SPLIT_GAP_PERCENT_DEFAULT, SPLIT_GAP_PERCENT_MAX, SPLIT_GAP_PERCENT_MIN, SplitConfig,
};
pub use mode::{SPLIT_AUTO_MIN_WIDTH_PT, SplitMode};

use crate::layout::KeyboardMode;
use crate::layout::keyboard::EDGE_PT;
use crate::session::InputLanguage;

/// 分体布局单侧半区的标准宽度单位（每侧 5 键）。
pub(in crate::layout) const SPLIT_SIDE_UNITS: f32 = 5.0;

/// 判断当前布局模式、语言与中英状态组合是否支持分体排布。
pub(in crate::layout) fn supports_split(
    mode: KeyboardMode,
    language: InputLanguage,
    chinese_mode: bool,
) -> bool {
    match mode {
        KeyboardMode::Numeric => false,
        KeyboardMode::Symbols => true,
        _ if language == InputLanguage::Japanese => true,
        KeyboardMode::Qwerty | KeyboardMode::Wubi | KeyboardMode::Shuangpin => true,
        KeyboardMode::FourteenKey
        | KeyboardMode::Zhuyin
        | KeyboardMode::NineKey
        | KeyboardMode::Stroke => !chinese_mode,
    }
}

/// 按画布像素宽度、缩放倍数与中缝百分比计算单侧半区像素宽度。
pub(in crate::layout) fn split_side_width_px(width_px: f32, scale: f32, gap_percent: u16) -> f32 {
    let inner_w_pt = ((width_px / scale) - EDGE_PT * 2.0).max(200.0);
    let total_units = SPLIT_SIDE_UNITS * 2.0;
    let min_gap_pt = (inner_w_pt * 0.12).max(inner_w_pt - total_units * 68.0);
    let max_gap_pt = (inner_w_pt - total_units * 40.0)
        .max(inner_w_pt * 0.36)
        .min((inner_w_pt - total_units * 24.0).max(min_gap_pt));
    let clamped = gap_percent.clamp(SPLIT_GAP_PERCENT_MIN, SPLIT_GAP_PERCENT_MAX);
    // 中点对应可调间距的 20%，两侧分别线性插值到最窄和最宽。
    let offset = (f32::from(clamped) - f32::from(SPLIT_GAP_PERCENT_DEFAULT))
        / f32::from(SPLIT_GAP_PERCENT_MAX - SPLIT_GAP_PERCENT_DEFAULT);
    let t = 0.2 + offset * if offset < 0.0 { 0.2 } else { 0.8 };
    let gap_pt = min_gap_pt + (max_gap_pt - min_gap_pt) * t;
    ((inner_w_pt - gap_pt) * 0.5 * scale).max(1.0)
}
