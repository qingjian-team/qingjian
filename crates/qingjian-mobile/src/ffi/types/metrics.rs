//! C ABI 容器尺寸：宿主告诉键盘可用的宽高、缩放与安全区。

use crate::layout::SurfaceMetrics;

/// 键盘容器的尺寸与缩放。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct QjMetrics {
    /// 容器逻辑宽度（点）。
    pub width_pt: f32,

    /// 容器逻辑高度（点）。
    pub height_pt: f32,

    /// 屏幕缩放倍数。
    pub scale: f32,

    /// 底部安全区留白（点）。
    pub safe_bottom_pt: f32,

    /// 非 0 表示必须显示地球键。
    pub needs_globe_key: u8,

    /// 非 0 表示中文态使用全角标点。
    pub full_width_punct: u8,

    /// 键盘高度百分比（0 视为 100）。
    pub height_percent: u16,
}

impl From<QjMetrics> for SurfaceMetrics {
    fn from(value: QjMetrics) -> Self {
        Self {
            width_pt: value.width_pt,
            height_pt: value.height_pt,
            scale: value.scale,
            safe_bottom_pt: value.safe_bottom_pt,
            needs_globe_key: value.needs_globe_key != 0,
            chinese_mode: true,
            full_width_punct: value.full_width_punct != 0,
            height_percent: if value.height_percent == 0 {
                100
            } else {
                value.height_percent
            },
        }
    }
}
