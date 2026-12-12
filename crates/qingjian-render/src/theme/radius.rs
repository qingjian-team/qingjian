//! 主题的圆角：候选面板、候选窗口、符号面板与手机键盘的半径。
//!
//! 壳按这些值决定要不要垫系统材质；方角主题（墨岩）连装饰（`vcol` 的色块）也跟着方角。

use super::Theme;

/// 面板的圆角（点）。给壳与用例读，主题没写时是 `PanelSpec` 的缺省。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelCorners {
    pub radius: f32,
    pub cell_radius: f32,
}

impl Theme {
    /// 候选面板的圆角半径（点）。墨岩是 0（方角），青简是 10。
    ///
    /// 壳的小装饰（`vcol` 的色块）跟着它走：主题方角，装饰也是方角。
    pub fn panel_radius(&self) -> f32 {
        self.file().panel.radius
    }

    /// 手机键盘每个键的圆角（主题 `keyboard.touch_key_radius`，点）；主题没写是 `None`，手机壳用自己的缺省。
    pub fn touch_key_radius(&self) -> Option<f32> {
        self.file().keyboard.touch_key_radius
    }

    /// 手机键盘整块的圆角（主题 `keyboard.touch_radius`，点）；主题没写是 `None`。
    pub fn touch_radius(&self) -> Option<f32> {
        self.file().keyboard.touch_radius
    }

    /// 候选窗口根的圆角（点）。主题把窗口半径写成 0 就是方角主题（墨岩那种）：
    /// 壳据此决定要不要垫系统材质——Windows 11 的亚克力由 DWM 自己按圆角裁，
    /// 方角主题垫上去反而会被裁回圆角。
    pub fn window_radius(&self) -> f32 {
        crate::theme::file::node::NodeKind::radius_of(&self.file().windows.vertical.kind)
    }

    /// 符号 / 翻译 / 搜索 / 表情面板的圆角。方角主题（墨岩）这里是 0。
    pub fn panel_corners(&self) -> PanelCorners {
        PanelCorners {
            radius: self.file().panel.radius,
            cell_radius: self.file().panel.cell_radius,
        }
    }
}
