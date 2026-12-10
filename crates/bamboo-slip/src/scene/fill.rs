//! 盒子的填充：纯色、线性 / 径向渐变、图片（PNG 或 SVG）。颜色已按外观与数据解析好，长度已是像素。

use std::sync::Arc;

use tiny_skia::Pixmap;

use crate::color::Color;
use crate::svg_image::SvgImage;

#[derive(Debug, Clone)]
pub enum Fill {
    Solid(Color),

    /// 不叠在已经画了的东西上，直接把这块换成这个颜色：在不透明的底上开一块半透明的窗，
    /// 透出窗口背后的系统材质（[`crate::Backdrop`]）。
    Cutout(Color),

    /// 角度同 CSS（度），色标（颜色、0–1 位置）。
    Linear {
        angle: f32,
        stops: Vec<(Color, f32)>,
    },

    /// 圆心按盒子宽高的比例，半径到最远的角。
    Radial {
        center: [f32; 2],

        stops: Vec<(Color, f32)>,
    },

    /// 图片：`slice` 是九宫格（切边按图片像素），`None` 整张拉伸；`pixels_per_px` 是一个画布像素对几个图片像素。
    Image {
        pixmap: Arc<Pixmap>,

        slice: Option<NineSlice>,

        pixels_per_px: f32,
    },

    /// SVG：画的时候按盒子（拉伸）或原始尺寸 × `px_per_unit`（九宫格）栅格；`slice` 的切边按 SVG 单位。
    Svg {
        image: Arc<SvgImage>,

        slice: Option<NineSlice>,

        /// 一个 SVG 单位（点）对几个画布像素。
        px_per_unit: f32,
    },
}

/// 九宫格：四角原样贴，四边与中间按 `repeat` 铺满。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NineSlice {
    /// 四边切进去的宽度（上右下左）。
    pub edges: [f32; 4],

    pub repeat: SliceRepeat,
}

/// 九宫格四边与中间怎么铺满。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SliceRepeat {
    /// 一块拉伸到整段长度。
    #[default]
    Stretch,

    /// 按整块平铺，块数取最接近的整数，每块略微伸缩把整段正好铺满（同 CSS `border-image-repeat: round`）：
    /// 条纹、齿孔这类周期图案不变形，两端也不会出现半块。
    Round,
}
