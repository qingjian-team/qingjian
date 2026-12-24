//! 单个键帽的几何槽位与视觉样式分类。

pub(super) mod style;

use bamboo_slip::DirtyRect;

use self::style::KeyStyle;
use super::KeyAction;

#[derive(Debug, Clone)]
pub struct KeySlot {
    /// 在当前布局里的稳定下标。
    pub id: usize,

    /// 主显示文案。
    pub label: String,

    /// 次级角标或副标（QWERTY / 十四键右上角数字/符号、九宫格顶部数字）。
    pub sub_label: Option<String>,

    /// 键帽左上角提示（双拼翘舌声母 `zh` / `ch` / `sh`）。
    pub top_hint: Option<String>,

    /// 键帽底部提示（双拼韵母，如 `ong iong`）。
    pub bottom_hint: Option<String>,

    /// 键帽视觉分类。
    pub style: KeyStyle,

    /// 是否支持按压弹起气泡（字母键与数字键）。
    pub popup: bool,

    /// 按键语义动作。
    pub action: KeyAction,

    /// 左上角 x（像素）。
    pub x: f32,

    /// 左上角 y（像素）。
    pub y: f32,

    /// 宽度（像素）。
    pub width: f32,

    /// 高度（像素）。
    pub height: f32,
}

impl KeySlot {
    /// 回车键写着输入框动作（「发送」「搜索」等）而不是换行；长按这种回车插入换行。
    pub fn is_action_return(&self) -> bool {
        matches!(self.action, KeyAction::Return) && !self.label.is_empty()
    }

    /// 像素点 `(px, py)` 是否落在该键帽内。
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }

    /// 键帽及底部压痕阴影覆盖的脏矩形。
    pub fn dirty_rect(&self, scale: f32, max_w: u32, max_h: u32) -> DirtyRect {
        let pad = (2.0 * scale).ceil();
        DirtyRect::from_bounds(
            self.x - pad,
            self.y - pad,
            self.x + self.width + pad,
            self.y + self.height + (3.0 * scale).ceil(),
            max_w,
            max_h,
        )
    }

    /// 按压弹起气泡覆盖的像素矩形 `(x, y, width, height)`。
    pub fn popup_bounds(&self, scale: f32, surface_width: f32) -> (f32, f32, f32, f32) {
        let gap_x = 2.5 * scale;
        let grow = 7.0 * scale;
        let row_h = self.height + 4.0 * scale;
        let left = (self.x - grow).max(gap_x);
        let right = (self.x + self.width + grow).min(surface_width - gap_x);
        let bottom = (self.y - 4.0 * scale).max(2.0 * scale);
        let top = (self.y - row_h - 2.0 * scale).max(2.0 * scale);
        (left, top, (right - left).max(1.0), (bottom - top).max(1.0))
    }

    /// 键帽与其弹起气泡共同覆盖的脏矩形。
    pub fn pressed_dirty_rect(&self, scale: f32, max_w: u32, max_h: u32) -> DirtyRect {
        let base = self.dirty_rect(scale, max_w, max_h);
        if !self.popup
            && !matches!(
                self.action,
                KeyAction::Backspace | KeyAction::NineKeyDigit(_) | KeyAction::StrokeKey { .. }
            )
        {
            return base;
        }
        let (px, py, pw, ph) = self.popup_bounds(scale, max_w as f32);
        let pad = (3.0 * scale).ceil();
        let pop = DirtyRect::from_bounds(
            px - pad,
            py - pad,
            px + pw + pad,
            py + ph + pad,
            max_w,
            max_h,
        );
        base.union(pop)
    }
}
