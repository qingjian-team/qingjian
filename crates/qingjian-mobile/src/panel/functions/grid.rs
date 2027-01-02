//! 功能面板「常用功能」宫格的共享几何排布：绘制、命中与无障碍节点同源计算。

use crate::panel::rect::PanelRect;

/// 功能面板宫格几何参数：自适应 10/11 项与 70%–150% 键盘高度，确保所有格子落在内容卡片内。
#[derive(Debug, Clone, Copy)]
pub(in crate::panel) struct FunctionGridLayout {
    /// 宫格所在内容卡片区域。
    pub(in crate::panel) card: PanelRect,

    /// 列数（10 项及以下 5 列，11 项及以上宽屏 6 列、窄屏 4 列）。
    pub(in crate::panel) cols: usize,

    /// 行数。
    pub(in crate::panel) rows: usize,

    /// 单格像素宽。
    pub(in crate::panel) cell_w: f32,

    /// 单格像素高。
    pub(in crate::panel) cell_h: f32,

    /// 首行顶边像素纵坐标（在内容卡片内垂直居中）。
    pub(in crate::panel) top: f32,

    /// 紧凑行高下的视觉等比缩放系数（`0.62..=1.0`）。
    pub(in crate::panel) visual_scale: f32,
}

impl FunctionGridLayout {
    /// 按内容卡片尺寸、像素缩放与功能项总数构造宫格排布。
    pub(in crate::panel) fn new(card: PanelRect, scale: f32, count: usize) -> Self {
        let cols = if count <= 10 {
            5
        } else if card.w / scale >= 432.0 {
            6
        } else {
            4
        };
        let rows = count.div_ceil(cols).max(1);
        let pad_y = (8.0 * scale).min(card.h * 0.08);
        let avail_h = (card.h - pad_y * 2.0).max(1.0);
        let cell_w = card.w / cols as f32;
        let cell_h = (86.0 * scale).min(avail_h / rows as f32);
        let top = card.y + (card.h - cell_h * rows as f32).max(0.0) * 0.5;
        let visual_scale = (cell_h / (86.0 * scale)).clamp(0.62, 1.0);
        Self {
            card,
            cols,
            rows,
            cell_w,
            cell_h,
            top,
            visual_scale,
        }
    }

    /// 第 `idx` 个功能项对应的像素矩形。
    pub(in crate::panel) fn cell_rect(&self, idx: usize) -> PanelRect {
        let col = idx % self.cols;
        let row = idx / self.cols;
        PanelRect {
            x: self.card.x + col as f32 * self.cell_w,
            y: self.top + row as f32 * self.cell_h,
            w: self.cell_w,
            h: self.cell_h,
        }
    }

    /// 将点击坐标映射到功能项下标；落在宫格之外或超出项数时返回 `None`。
    pub(in crate::panel) fn hit_index(&self, px: f32, py: f32, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let grid_bottom = self.top + self.rows as f32 * self.cell_h;
        if px < self.card.x || px > self.card.x + self.card.w || py < self.top || py > grid_bottom {
            return None;
        }
        let col = (((px - self.card.x) / self.cell_w).floor() as usize).min(self.cols - 1);
        let row = (((py - self.top) / self.cell_h).floor() as usize).min(self.rows - 1);
        let idx = row * self.cols + col;
        (idx < count).then_some(idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_columns_threshold_and_edge_hits() {
        let scale = 2.0;
        let card_narrow = PanelRect {
            x: 20.0,
            y: 124.0,
            w: 431.9 * scale,
            h: 220.0 * scale,
        };
        let g10 = FunctionGridLayout::new(card_narrow, scale, 10);
        assert_eq!((g10.cols, g10.rows), (5, 2));

        let g11_narrow = FunctionGridLayout::new(card_narrow, scale, 11);
        assert_eq!((g11_narrow.cols, g11_narrow.rows), (4, 3));
        // 精确右缘命中应夹到最后一列，末行空尾格返回 None
        let row0_y = g11_narrow.cell_rect(0).y + 1.0;
        assert_eq!(
            g11_narrow.hit_index(card_narrow.x + card_narrow.w, row0_y, 11),
            Some(3)
        );
        let empty_tail = g11_narrow.cell_rect(11);
        assert_eq!(
            g11_narrow.hit_index(empty_tail.x + 1.0, empty_tail.y + 1.0, 11),
            None
        );

        let card_wide = PanelRect {
            w: 432.0 * scale,
            ..card_narrow
        };
        let g11_wide = FunctionGridLayout::new(card_wide, scale, 11);
        assert_eq!((g11_wide.cols, g11_wide.rows), (6, 2));
        assert_eq!(g11_wide.hit_index(card_wide.x, g11_wide.top, 0), None);
    }
}
