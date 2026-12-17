//! 工具栏横滑的追踪态。

/// 空闲工具栏中间区水平拖拽滚动追踪态。
#[derive(Debug, Clone, Copy)]
pub(in crate::keyboard) struct ToolbarDrag {
    pub(in crate::keyboard) pointer_id: u64,
    pub(in crate::keyboard) start_x: f32,
    pub(in crate::keyboard) start_scroll_px: f32,
    pub(in crate::keyboard) dragged: bool,
    pub(in crate::keyboard) last_x: f32,
    pub(in crate::keyboard) last_ms: u64,
    pub(in crate::keyboard) velocity_px_s: f32,
}
