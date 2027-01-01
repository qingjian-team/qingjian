//! 候选条非组句态可定制工具栏、高度调节手柄与组句态右端展开按钮的共享几何定义。

mod action;
mod button;
mod tool;

pub use action::ToolbarAction;
pub use button::ToolbarButton;
pub use tool::ToolbarTool;

use crate::layout::KeyboardLayout;
use crate::surface::icons::PanelIcon;

pub(in crate::panel) mod badge;
pub(in crate::panel) mod editor;

/// 组句态候选条右端展开按钮逻辑宽度（点）。
pub const EXPAND_BUTTON_PT: f32 = 46.0;

/// 工具栏左右固定区宽度（点）。
pub const TOOLBAR_EDGE_PT: f32 = 62.0;

/// 工具栏中间区一屏最多同时展示的槽位数（与安卓 `Toolbar.VISIBLE_SLOTS = 5` 同值）。
pub const TOOLBAR_VISIBLE_SLOTS: usize = 5;

/// 计算默认工具栏按钮布局（供单测使用，等价于 `toolbar_buttons_for(..., &ToolbarTool::DEFAULT, 0.0)`）。
#[cfg(test)]
pub fn toolbar_buttons(layout: &KeyboardLayout, traditional: bool) -> Vec<ToolbarButton> {
    toolbar_buttons_for(layout, &ToolbarTool::DEFAULT, traditional, 0.0).0
}

/// 工具栏浮起圆角卡片像素矩形 `(x, y, width, height)`。
pub fn toolbar_card_rect(layout: &KeyboardLayout) -> (f32, f32, f32, f32) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let top = layout.strip_top_px();
    let h = layout.strip_height_px;
    let inset = 6.0 * scale;
    let bottom_inset = 4.0 * scale;
    (
        inset,
        top + inset,
        (w - inset * 2.0).max(1.0),
        (h - inset - bottom_inset).max(1.0),
    )
}

/// 工具栏中间可滚动区像素范围 `(left_x, right_x)`。
pub fn toolbar_middle_range(layout: &KeyboardLayout) -> (f32, f32) {
    let w = layout.width_px as f32;
    let edge_w = (TOOLBAR_EDGE_PT * layout.scale).min(w * 0.25);
    (edge_w, (w - edge_w).max(edge_w))
}

/// 按自定义工具列表与水平滚动偏移计算工具栏按钮槽位，返回 `(buttons, max_scroll_px)`。
/// 两端固定 62dp（左品牌标、右收起图标），中间最多显示 5 格平分宽度，超出可横滑。
pub fn toolbar_buttons_for(
    layout: &KeyboardLayout,
    tools: &[ToolbarTool],
    _traditional: bool,
    scroll_px: f32,
) -> (Vec<ToolbarButton>, f32) {
    let w = layout.width_px as f32;
    let top = layout.strip_top_px();
    let h = layout.strip_height_px;
    let (mid_left, mid_right) = toolbar_middle_range(layout);
    let edge_w = mid_left;
    let mid_w = (mid_right - mid_left).max(1.0);

    let mut out = Vec::with_capacity(tools.len() + 2);
    out.push(ToolbarButton {
        label: "功能",
        icon: None,
        active: false,
        action: ToolbarAction::Functions,
        x: 0.0,
        y: top,
        width: edge_w,
        height: h,
    });

    let mut max_scroll = 0.0f32;
    if !tools.is_empty() {
        let visible = tools.len().clamp(1, TOOLBAR_VISIBLE_SLOTS) as f32;
        let slot_w = mid_w / visible;
        max_scroll = (slot_w * tools.len() as f32 - mid_w).max(0.0);
        let offset = scroll_px.clamp(0.0, max_scroll);
        for (i, &tool) in tools.iter().enumerate() {
            let x = mid_left + i as f32 * slot_w - offset;
            out.push(ToolbarButton {
                label: tool.label(),
                icon: Some(tool.icon()),
                active: tool == ToolbarTool::SplitKeyboard && layout.split_enabled,
                action: tool.to_action(),
                x,
                y: top,
                width: slot_w,
                height: h,
            });
        }
    }

    out.push(ToolbarButton {
        label: "收起键盘",
        icon: Some(PanelIcon::Hide),
        active: false,
        action: ToolbarAction::HideKeyboard,
        x: mid_right,
        y: top,
        width: (w - mid_right).max(1.0),
        height: h,
    });

    (out, max_scroll)
}

/// 高度调节手柄右侧「完成」胶囊按钮矩形 `(x, y, width, height)`。
pub fn resize_done_rect(layout: &KeyboardLayout) -> (f32, f32, f32, f32) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let strip_top = layout.strip_top_px();
    let cy = strip_top + layout.strip_height_px * 0.5;
    let left = (w - 76.0 * scale).max(0.0);
    let right = (w - 12.0 * scale).max(left + 1.0);
    let top = (cy - 15.0 * scale).max(strip_top + 2.0 * scale);
    let height = (30.0 * scale).min((layout.strip_height_px - 4.0 * scale).max(1.0));
    (left, top, right - left, height)
}

/// 计算组句态候选条右端「展开候选网格」按钮矩形 `(x, y, width, height)`。
pub fn expand_button_rect(layout: &KeyboardLayout) -> (f32, f32, f32, f32) {
    let btn_w = (EXPAND_BUTTON_PT * layout.scale).min(layout.width_px as f32 * 0.2);
    let x = (layout.width_px as f32 - btn_w).max(0.0);
    (x, layout.strip_top_px(), btn_w, layout.strip_height_px)
}
