//! 当前正在展示的自绘长按选择气泡。

use bamboo_slip::DirtyRect;
use serde::Serialize;

use crate::gesture::choice::item::ChoiceItem;
use crate::gesture::choice::kind::ChoiceKind;

/// 用于快速比较气泡渲染状态是否变化的紧凑签名。
pub type ChoicePopupSig = (usize, Option<usize>, i32, i32, i32, i32, bool);

/// 开始跟手滑动选区的最小位移（逻辑点，与安卓 `TRACK_SLOP_DP` 同值）。
const TRACK_SLOP_PT: f32 = 10.0;

/// 竖排气泡允许手指左右偏出的容差（逻辑点，与安卓 `SIDE_SLOP_DP` 同值）。
const VERTICAL_SIDE_SLOP_PT: f32 = 36.0;

/// 竖排气泡单行高度（逻辑点）。
const VERTICAL_ROW_PT: f32 = 40.0;

/// 气泡内边距（逻辑点）。
const POPUP_MARGIN_PT: f32 = 5.0;

/// 当前正在展示的自绘长按选择气泡。
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveChoicePopup {
    /// 触发并控制本气泡的手指 id。
    pub pointer_id: u64,

    /// 业务语义。
    pub kind: ChoiceKind,

    /// 气泡内各选项。
    pub items: Vec<ChoiceItem>,

    /// 当前高亮项下标；`None` 表示手指移出取消区，抬手不提交。
    pub highlighted: Option<usize>,

    /// 是否竖排（语言键为 `true`，其余为 `false`）。
    pub vertical: bool,

    /// 气泡左上角 x（像素）。
    pub x: f32,

    /// 气泡左上角 y（像素）。
    pub y: f32,

    /// 气泡总宽（像素）。
    pub width: f32,

    /// 气泡总高（像素）。
    pub height: f32,

    /// 每项在气泡内的相对起点与尺寸 `(start, size)`（横排沿 x，竖排沿 y）。
    pub slots: Vec<(f32, f32)>,

    /// 发起长按时的手指锚点 x（像素，用于 10pt 防抖）。
    pub anchor_x: f32,

    /// 发起长按时的手指锚点 y（像素，用于 10pt 防抖）。
    pub anchor_y: f32,

    /// 手指下滑超过此 y 坐标视为取消选择。
    pub cancel_below_y: f32,

    /// 为 `true` 时要求手指实际滑入气泡垂直范围内才算选中（如仅有「删除」的候选长按气泡，防松手误删）。
    pub require_inside_y: bool,

    /// 是否已超过防抖阈值开始跟手选区。
    pub tracking: bool,
}

impl ActiveChoicePopup {
    /// 构造横排选择气泡（支持弹在锚点上方，或候选条下方 `place_below = true`）。
    #[allow(clippy::too_many_arguments)]
    pub fn build_horizontal(
        pointer_id: u64,
        kind: ChoiceKind,
        items: Vec<ChoiceItem>,
        initial: Option<usize>,
        item_widths_px: &[f32],
        anchor_x: f32,
        anchor_y: f32,
        edge_y: f32,
        place_below: bool,
        allow_overflow_top: bool,
        centred: bool,
        require_inside_y: bool,
        cancel_below_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        scale: f32,
    ) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let margin = POPUP_MARGIN_PT * scale;
        let min_item_w = 38.0 * scale;
        let has_notes = items.iter().any(|item| !item.note.is_empty());
        let height = (if has_notes { 58.0 } else { 46.0 }) * scale;

        let mut slots = Vec::with_capacity(items.len());
        let mut cursor = margin;
        for (i, _) in items.iter().enumerate() {
            let w = item_widths_px
                .get(i)
                .copied()
                .unwrap_or(min_item_w)
                .max(min_item_w);
            slots.push((cursor, w));
            cursor += w;
        }
        let mut total_w = cursor + margin;
        let max_w = (canvas_w - margin * 2.0).max(min_item_w);
        if total_w > max_w {
            let inner_avail = (max_w - margin * 2.0).max(1.0);
            let inner_raw = (cursor - margin).max(1.0);
            let ratio = inner_avail / inner_raw;
            let mut next_x = margin;
            for (start, size) in &mut slots {
                *start = next_x;
                *size *= ratio;
                next_x += *size;
            }
            total_w = max_w;
        }

        let initial_clamped = initial.map(|idx| idx.min(items.len() - 1));
        let target = slots[initial_clamped.unwrap_or(0)];
        let offset = if centred {
            total_w * 0.5
        } else {
            target.0 + target.1 * 0.5
        };
        let x = (anchor_x - offset).clamp(margin, (canvas_w - total_w - margin).max(margin));
        let gap = 3.0 * scale;
        let y = if place_below {
            (edge_y + gap).clamp(margin, (canvas_h - height - margin).max(margin))
        } else if allow_overflow_top {
            (edge_y - height - gap).min((canvas_h - height - margin).max(margin))
        } else {
            (edge_y - height - gap).clamp(margin, (canvas_h - height - margin).max(margin))
        };

        Some(Self {
            pointer_id,
            kind,
            items,
            highlighted: initial_clamped,
            vertical: false,
            x,
            y,
            width: total_w,
            height,
            slots,
            anchor_x,
            anchor_y,
            cancel_below_y,
            require_inside_y,
            tracking: false,
        })
    }

    /// 构造竖排选择气泡（用于语言键长按切换中文 / English / 日本語）。
    #[allow(clippy::too_many_arguments)]
    pub fn build_vertical(
        pointer_id: u64,
        kind: ChoiceKind,
        items: Vec<ChoiceItem>,
        initial: usize,
        content_width_px: f32,
        anchor_x: f32,
        anchor_y: f32,
        bottom_y: f32,
        allow_overflow_top: bool,
        cancel_below_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        scale: f32,
    ) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let margin = POPUP_MARGIN_PT * scale;
        let row_h = VERTICAL_ROW_PT * scale;
        let width = (content_width_px + margin * 2.0)
            .max(92.0 * scale)
            .min((canvas_w - margin * 2.0).max(60.0 * scale));
        let height = margin * 2.0 + row_h * items.len() as f32;
        let slots = (0..items.len())
            .map(|i| (margin + i as f32 * row_h, row_h))
            .collect();
        let x = (anchor_x - width * 0.5).clamp(margin, (canvas_w - width - margin).max(margin));
        let y = if allow_overflow_top {
            (bottom_y - height - 3.0 * scale).min((canvas_h - height - margin).max(margin))
        } else {
            (bottom_y - height - 3.0 * scale)
                .clamp(margin, (canvas_h - height - margin).max(margin))
        };

        let initial_clamped = initial.min(items.len() - 1);
        Some(Self {
            pointer_id,
            kind,
            items,
            highlighted: Some(initial_clamped),
            vertical: true,
            x,
            y,
            width,
            height,
            slots,
            anchor_x,
            anchor_y,
            cancel_below_y,
            require_inside_y: false,
            tracking: false,
        })
    }

    /// 根据手指移动坐标更新高亮项，返回高亮是否发生变化。
    pub fn track(&mut self, px: f32, py: f32, scale: f32) -> bool {
        if py > self.cancel_below_y {
            self.tracking = true;
            if self.highlighted.is_some() {
                self.highlighted = None;
                return true;
            }
            return false;
        }
        let moved = if self.vertical {
            (py - self.anchor_y).abs()
        } else if self.require_inside_y {
            (px - self.anchor_x).hypot(py - self.anchor_y)
        } else {
            (px - self.anchor_x).abs()
        };
        if moved > TRACK_SLOP_PT * scale {
            self.tracking = true;
        }
        if !self.tracking {
            return false;
        }
        let next = if self.vertical {
            let local_x = px - self.x;
            let slop = VERTICAL_SIDE_SLOP_PT * scale;
            if local_x < -slop || local_x > self.width + slop {
                None
            } else {
                let local_y = py - self.y;
                if local_y >= self.height {
                    self.highlighted
                } else if local_y < 0.0 {
                    Some(0)
                } else {
                    self.slots
                        .iter()
                        .position(|(start, size)| local_y >= *start && local_y < *start + *size)
                        .or_else(|| {
                            if local_y < POPUP_MARGIN_PT * scale {
                                Some(0)
                            } else {
                                self.slots.len().checked_sub(1)
                            }
                        })
                }
            }
        } else if self.require_inside_y
            && if self.y < 0.0 {
                py > 0.0
            } else {
                py < self.y || py > self.y + self.height
            }
        {
            None
        } else {
            let local_x = px - self.x;
            self.slots
                .iter()
                .position(|(start, size)| local_x >= *start && local_x < *start + *size)
        };

        if next != self.highlighted {
            self.highlighted = next;
            true
        } else {
            false
        }
    }

    /// 计算气泡覆盖的脏矩形（含圆角投影余量）。
    pub fn dirty_rect(&self, canvas_w: u32, canvas_h: u32, scale: f32) -> DirtyRect {
        let pad = (3.0 * scale).ceil();
        DirtyRect::from_bounds(
            self.x - pad,
            self.y - pad,
            self.x + self.width + pad,
            self.y + self.height + pad,
            canvas_w,
            canvas_h,
        )
    }

    /// 用于增量渲染比对的紧凑签名。
    pub fn signature(&self) -> ChoicePopupSig {
        (
            self.items.len(),
            self.highlighted,
            self.x.round() as i32,
            self.y.round() as i32,
            self.width.round() as i32,
            self.height.round() as i32,
            self.vertical,
        )
    }

    /// 导出供 Android 原生越顶浮层（`PopupWindow`）渲染的精确几何与状态 JSON。
    pub fn to_json(&self) -> String {
        #[derive(Serialize)]
        struct Wire<'a> {
            x: f32,
            y: f32,
            width: f32,
            height: f32,
            vertical: bool,
            highlighted: Option<usize>,
            slots: &'a [(f32, f32)],
            items: &'a [ChoiceItem],
        }
        serde_json::to_string(&Wire {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            vertical: self.vertical,
            highlighted: self.highlighted,
            slots: &self.slots,
            items: &self.items,
        })
        .unwrap_or_default()
    }
}
