//! 单根手指按下时落在哪里，以及之后跟踪手势要用的状态。

use crate::gesture::pointer::flick::FlickDir;
use crate::gesture::pointer::ledger::DragLedger;

/// 单根活跃手指的跟踪目标。
#[derive(Debug, Clone, Copy)]
pub(crate) enum PointerTarget {
    /// 按在某个键帽上。
    Key {
        /// 当前命中的键帽 id。
        key_id: usize,

        /// 按下时的 x 像素坐标（用于划键扇形判定、空格横滑与删除键横拖基准）。
        down_x: f32,

        /// 按下时的 y 像素坐标（用于划键扇形判定）。
        down_y: f32,

        /// 当前已达阈值的划键方向（`FlickDir::None` 表示未触发划键）。
        flick_dir: FlickDir,

        /// 是否已偏离划键扇形或已被长按连删/拖删接管（一旦置真本笔不再当划键）。
        flick_broken: bool,

        /// 空格键是否已进入横向移动光标模式。
        cursor_mode: bool,

        /// 空格横滑上一次触发步进的 x 像素锚点。
        cursor_anchor_x: f32,

        /// 删除键是否已进入横向左拖删词 / 右滑放回模式。
        delete_drag: bool,

        /// 删除键左拖的步数记账。
        delete_ledger: DragLedger,

        /// 是否已经提前触发（例如双指重叠时被后一指抢先触发，或退格按下即触发）。
        triggered: bool,
    },

    /// 按在九宫格/数字键盘左侧栏条目上。
    Side {
        /// 条目下标。
        index: usize,
    },

    /// 按在候选条上（支持点击选词或水平拖拽滚动）。
    Strip {
        /// 按下时的 x 像素坐标。
        start_x: f32,

        /// 按下时的候选条滚动偏移（像素）。
        start_scroll: f32,

        /// 按下时命中的候选下标。
        down_candidate: Option<usize>,

        /// 是否已转为水平滚动（超过拖拽阈值后抬手不选词）。
        dragged: bool,

        /// 上一次移动样本 x（用于估算松手惯性速度）。
        last_x: f32,

        /// 上一次移动样本时间戳（ms）。
        last_ms: u64,

        /// 平滑后的水平滚动速度（px/s，正值表示 scroll_px 增大）。
        velocity_px_s: f32,
    },
}
