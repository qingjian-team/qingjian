//! 单个可访问交互节点的屏幕像素描述。

use serde::Serialize;

use crate::accessibility::role::AccessibilityRole;

/// 单个可访问交互节点的屏幕像素描述。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AccessibilityNode {
    /// 稳定虚拟节点 id（供 TalkBack `virtualViewId` 使用）。
    pub id: u32,

    /// 朗读文案。
    pub label: String,

    /// 语义角色。
    pub role: AccessibilityRole,

    /// 左上角 x（像素）。
    pub x: f32,

    /// 左上角 y（像素）。
    pub y: f32,

    /// 宽度（像素）。
    pub width: f32,

    /// 高度（像素）。
    pub height: f32,

    /// 是否处于选中 / 激活态（如 Shift 锁定、繁体开启、当前分类）。
    pub active: bool,
}
