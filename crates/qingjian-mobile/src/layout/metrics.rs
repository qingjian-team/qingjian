//! 移动端键盘容器的外部尺寸与平台约束参数。

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceMetrics {
    /// 容器逻辑宽度（点 / dp）。
    pub width_pt: f32,

    /// 容器逻辑高度（点 / dp，含候选条与底部安全区）。
    pub height_pt: f32,

    /// 屏幕像素缩放倍数（iOS 2.0/3.0，Android density 2.0–4.0）。
    pub scale: f32,

    /// 底部安全区留白（点，如 iPhone Home Indicator 高度；宿主已避让时传 0）。
    pub safe_bottom_pt: f32,

    /// 是否必须显示系统切换输入法地球键（iOS `UIInputViewController.needsInputModeSwitchKey`）。
    pub needs_globe_key: bool,

    /// 当前是否中文输入态（影响底排标点与中/英键文案）。
    pub chinese_mode: bool,

    /// 中文模式下是否使用全角标点。
    pub full_width_punct: bool,

    /// 键盘高度百分比（缺省 100）。
    pub height_percent: u16,
}

impl Default for SurfaceMetrics {
    fn default() -> Self {
        Self {
            width_pt: 390.0,
            height_pt: 268.0,
            scale: 3.0,
            safe_bottom_pt: 0.0,
            needs_globe_key: true,
            chinese_mode: true,
            full_width_punct: true,
            height_percent: 100,
        }
    }
}

impl SurfaceMetrics {
    /// 像素总宽（至少 1）。
    pub fn width_px(&self) -> u32 {
        (self.width_pt.max(240.0) * self.clamped_scale()).round() as u32
    }

    /// 像素总高（至少 1）。
    pub fn height_px(&self) -> u32 {
        (self.height_pt.max(180.0) * self.clamped_scale()).round() as u32
    }

    /// 安全范围内的缩放倍数。
    pub fn clamped_scale(&self) -> f32 {
        self.scale.clamp(1.0, 4.5)
    }
}
