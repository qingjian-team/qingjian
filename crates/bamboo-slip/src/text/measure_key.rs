//! 整形缓存的样式键：只含影响排版与字形位置的部分（颜色、描边、压线、gamma 不影响）。
//! 文字本身作为内层 `HashMap<String, _>` 的键，查缓存时直接借用 `&str`，不分配 `String`。

use super::TextStyle;
use super::font::{FamilyId, FontWeight};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct MeasureKey {
    /// 字号、字号（点，字距表按它查）、行高的位模式。
    metrics: [u32; 3],

    weight: FontWeight,

    italic: bool,

    family: FamilyId,

    /// 折行宽度的位模式；不折行为 `None`。
    width: Option<u32>,

    /// 折行开关（影响 `TextSize::height` 的行数计算）。
    wrap: bool,
}

impl MeasureKey {
    pub(super) fn new(style: &TextStyle, width: Option<f32>) -> Self {
        Self {
            metrics: [
                style.size.to_bits(),
                style.points.to_bits(),
                style.line_height.to_bits(),
            ],
            weight: style.weight,
            italic: style.italic,
            family: style.family,
            width: width.map(f32::to_bits),
            wrap: style.wrap,
        }
    }
}
