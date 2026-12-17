//! 无障碍节点导出：向 Android TalkBack（`ExploreByTouchHelper`）与 iOS VoiceOver（`UIAccessibilityElement`）
//! 提供当前帧全部可交互区域的标签、语义角色与像素边界，避免壳侧重复计算任何布局坐标。

mod node;
mod role;

pub use node::AccessibilityNode;
pub use role::AccessibilityRole;
