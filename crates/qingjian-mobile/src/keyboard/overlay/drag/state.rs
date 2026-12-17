//! 面板拖动的统一追踪态。

/// 面板垂直拖拽滚动、剪贴板左滑删除与拆词横向连选的统一追踪态。
#[derive(Debug, Clone)]
pub(in crate::keyboard) struct PanelDrag {
    pub(in crate::keyboard) pointer_id: u64,
    pub(in crate::keyboard) start_x: f32,
    pub(in crate::keyboard) start_y: f32,
    pub(in crate::keyboard) start_scroll_y: f32,
    pub(in crate::keyboard) dragged: bool,
    /// 剪贴板卡片左滑删除候选下标与是否已锁定横向左滑。
    pub(in crate::keyboard) swipe_card: Option<usize>,
    pub(in crate::keyboard) swiping: bool,
    /// 拆词面板横向滑动连选状态。
    pub(in crate::keyboard) sweep_start: Option<usize>,
    pub(in crate::keyboard) sweep_end: Option<usize>,
    pub(in crate::keyboard) sweep_value: bool,
    pub(in crate::keyboard) sweep_base: Vec<bool>,
    pub(in crate::keyboard) sweeping: bool,
    /// 目录面板分类页签栏拖拽滚动（`Some(true)` = 竖排左列，`Some(false)` = 横排底栏）。
    pub(in crate::keyboard) tab_scroll_axis: Option<bool>,
    /// 常用语底部分组栏水平拖拽滚动。
    pub(in crate::keyboard) phrase_group_scroll: bool,
    /// 目录面板网格横向滑动切分类。
    pub(in crate::keyboard) catalog_swiping: bool,
    /// 上一次采样位置、时间戳与平滑滚动速度（px/s，正值表示 scroll 增大）。
    pub(in crate::keyboard) last_axis_pos: f32,
    pub(in crate::keyboard) last_ms: u64,
    pub(in crate::keyboard) velocity_px_s: f32,
}
