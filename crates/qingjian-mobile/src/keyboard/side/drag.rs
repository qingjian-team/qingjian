//! 左侧栏的拖动滚动追踪态。

/// 九宫格 / 数字键盘左侧栏垂直拖拽滚动追踪态。
#[derive(Debug, Clone, Copy)]
pub(in crate::keyboard) struct SideDrag {
    pub(in crate::keyboard) pointer_id: u64,
    pub(in crate::keyboard) last_y: f32,
    pub(in crate::keyboard) dragged: bool,
    pub(in crate::keyboard) last_ms: u64,
    pub(in crate::keyboard) velocity_px_s: f32,
}
