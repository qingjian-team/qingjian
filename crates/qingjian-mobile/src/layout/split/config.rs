//! 分体键盘配置参数（开关模式、重复 G/V 与中缝宽度比例）。

use super::SplitMode;

/// 分体中缝宽度最小百分比。
pub const SPLIT_GAP_PERCENT_MIN: u16 = 50;

/// 分体中缝宽度默认百分比。
pub const SPLIT_GAP_PERCENT_DEFAULT: u16 = 100;

/// 分体中缝宽度最大百分比。
pub const SPLIT_GAP_PERCENT_MAX: u16 = 150;

/// 分体键盘配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitConfig {
    /// 分体开关模式（关闭 / 自动 / 始终）。
    pub mode: SplitMode,

    /// 分体模式下是否在右半区重复 `G` 与 `V` 键，方便右手拇指就近输入。
    pub duplicate_keys: bool,

    /// 分体中缝宽度百分比（范围 `50..=150`，默认 `100`）。
    pub gap_percent: u16,
}

impl Default for SplitConfig {
    fn default() -> Self {
        Self {
            mode: SplitMode::Auto,
            duplicate_keys: true,
            gap_percent: SPLIT_GAP_PERCENT_DEFAULT,
        }
    }
}

impl SplitConfig {
    /// 裁剪到合法区间 `[SPLIT_GAP_PERCENT_MIN, SPLIT_GAP_PERCENT_MAX]` 内的中缝百分比。
    pub fn clamped_gap_percent(self) -> u16 {
        self.gap_percent
            .clamp(SPLIT_GAP_PERCENT_MIN, SPLIT_GAP_PERCENT_MAX)
    }

    /// 归一化到 `[0.0, 1.0]` 的中缝插值比例。
    pub fn gap_ratio(self) -> f32 {
        f32::from(self.clamped_gap_percent() - SPLIT_GAP_PERCENT_MIN)
            / f32::from(SPLIT_GAP_PERCENT_MAX - SPLIT_GAP_PERCENT_MIN)
    }
}
