//! 单个工具栏按钮的像素槽位。

use crate::panel::toolbar::action::ToolbarAction;
use crate::surface::icons::PanelIcon;

/// 单个工具栏按钮的像素槽位。
#[derive(Debug, Clone)]
pub struct ToolbarButton {
    /// 按钮语义标签（用于无障碍播报）。
    pub label: &'static str,

    /// 对应的矢量图标（左端品牌标为 `None`）。
    pub icon: Option<PanelIcon>,

    /// 是否处于激活高亮态（如繁体已开启）。
    pub active: bool,

    /// 点击触发的语义动作。
    pub action: ToolbarAction,

    /// 左上角 x（像素）。
    pub x: f32,

    /// 左上角 y（像素）。
    pub y: f32,

    /// 宽度（像素）。
    pub width: f32,

    /// 高度（像素）。
    pub height: f32,
}

impl ToolbarButton {
    /// 像素点 `(px, py)` 是否落在本按钮内。
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}
