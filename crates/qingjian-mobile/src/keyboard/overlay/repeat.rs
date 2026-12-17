//! 面板里按住连发（删键、方向键）的状态。

use crate::panel::PanelHit;

/// 面板内可连发按键（编辑板方向键/删键、符号与表情面板删键）的长按连发追踪态。
#[derive(Debug, Clone)]
pub(in crate::keyboard) struct PanelRepeat {
    pub(in crate::keyboard) pointer_id: u64,
    pub(in crate::keyboard) hit: PanelHit,
    pub(in crate::keyboard) down_x: f32,
    pub(in crate::keyboard) down_y: f32,
    pub(in crate::keyboard) next_fire_ms: u64,
    pub(in crate::keyboard) active: bool,
}
