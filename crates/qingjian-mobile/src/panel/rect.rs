//! 面板里各块区域的像素矩形。

/// 像素矩形。
#[derive(Debug, Clone, Copy)]
pub struct PanelRect {
    /// 左上角 x（像素）。
    pub x: f32,

    /// 左上角 y（像素）。
    pub y: f32,

    /// 宽度（像素）。
    pub w: f32,

    /// 高度（像素）。
    pub h: f32,
}

impl PanelRect {
    /// 像素点是否落在本矩形内。
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}
