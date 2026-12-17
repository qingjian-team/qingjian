//! 无障碍节点语义角色。

use serde::Serialize;

/// 无障碍节点语义角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessibilityRole {
    /// 软键盘按键。
    Key,

    /// 候选词槽位。
    Candidate,

    /// 工具栏或面板操作按钮。
    Button,

    /// 九宫格 / 数字键盘左侧栏条目。
    SideItem,
}
