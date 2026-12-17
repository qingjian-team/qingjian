//! 按矩形区域操作画布：只在脏矩形里画、从底图恢复、拷出像素与整块上下平移。

use tiny_skia::Pixmap;

use crate::canvas::Canvas;
use crate::canvas::dirty::DirtyRect;

impl Canvas {
    /// 按整数脏矩形压入裁剪区（与 [`Self::pop_clip`] 成对用）。
    pub fn push_dirty_clip(&mut self, rect: DirtyRect) {
        self.push_clip(
            rect.x as f32,
            rect.y as f32,
            rect.width as f32,
            rect.height as f32,
            0.0,
        );
    }

    /// 零克隆地把缓存底图 `base` 中 `rect` 区域按行恢复到当前画布（用于 120Hz 脏矩形局部重画前清回底图）。
    pub fn restore_rect(&mut self, base: &Pixmap, rect: DirtyRect) {
        let clipped = rect.clip_to(
            self.pixmap.width().min(base.width()),
            self.pixmap.height().min(base.height()),
        );
        if clipped.is_empty() {
            return;
        }
        let dst_w = self.pixmap.width() as usize;
        let src_w = base.width() as usize;
        let x0 = clipped.x as usize;
        let w = clipped.width as usize;
        let src = base.pixels();
        let dst = self.pixmap.pixels_mut();
        self.empty = false;
        for row in clipped.y..clipped.bottom() {
            let y = row as usize;
            let src_start = y * src_w + x0;
            let dst_start = y * dst_w + x0;
            dst[dst_start..dst_start + w].copy_from_slice(&src[src_start..src_start + w]);
        }
    }

    /// 把 `rect` 区域按紧凑 RGBA8 布局拷贝到 `out`（用于 Android `patchBitmap` 等局部上传）。
    /// `rect` 超出画布或 `out` 长度不足返回 `false`。
    pub fn copy_rect_to(&self, rect: DirtyRect, out: &mut [u8]) -> bool {
        if rect.is_empty() {
            return true;
        }
        if rect.right() > self.width() || rect.bottom() > self.height() {
            return false;
        }
        let row_bytes = rect.width as usize * 4;
        let Some(needed) = row_bytes.checked_mul(rect.height as usize) else {
            return false;
        };
        if out.len() < needed {
            return false;
        }
        let src = self.pixmap.data();
        let src_stride = self.width() as usize * 4;
        let x_bytes = rect.x as usize * 4;
        for i in 0..rect.height as usize {
            let src_start = (rect.y as usize + i) * src_stride + x_bytes;
            let dst_start = i * row_bytes;
            out[dst_start..dst_start + row_bytes]
                .copy_from_slice(&src[src_start..src_start + row_bytes]);
        }
        true
    }

    /// 把 `rect` 区域直接按行写入带行跨度 `dst_stride_bytes` 的外部锁定帧缓冲（对应坐标 `(rect.x, rect.y)`），
    /// 省去中间紧凑缓冲（配合 Android `AndroidBitmap_lockPixels` / `AHardwareBuffer` 或 iOS `IOSurface` 零拷贝写回）。
    pub fn copy_rect_to_strided(
        &self,
        rect: DirtyRect,
        dst: &mut [u8],
        dst_stride_bytes: usize,
    ) -> bool {
        if rect.is_empty() {
            return true;
        }
        if rect.right() > self.width() || rect.bottom() > self.height() {
            return false;
        }
        let x_bytes = rect.x as usize * 4;
        let row_bytes = rect.width as usize * 4;
        let Some(row_end) = x_bytes.checked_add(row_bytes) else {
            return false;
        };
        if row_end > dst_stride_bytes {
            return false;
        }
        let last_row = rect.bottom() as usize - 1;
        let Some(min_dst_len) = last_row
            .checked_mul(dst_stride_bytes)
            .and_then(|offset| offset.checked_add(row_end))
        else {
            return false;
        };
        if dst.len() < min_dst_len {
            return false;
        }
        let src = self.pixmap.data();
        let src_stride = self.width() as usize * 4;
        for row in rect.y as usize..rect.bottom() as usize {
            let src_start = row * src_stride + x_bytes;
            let dst_start = row * dst_stride_bytes + x_bytes;
            dst[dst_start..dst_start + row_bytes]
                .copy_from_slice(&src[src_start..src_start + row_bytes]);
        }
        true
    }

    /// 把矩形区域内的现有像素垂直平移，返回新露出来需要重绘的脏条带。
    ///
    /// `delta_y > 0` 表示滚轴向下增（内容上移 `delta_y` 像素，底部露出新条带）；
    /// `delta_y < 0` 表示滚轴向上减（内容下移 `|delta_y|` 像素，顶部露出新条带）。
    pub fn scroll_rect_vertical(&mut self, rect: DirtyRect, delta_y: i32) -> DirtyRect {
        let rect = rect.clip_to(self.pixmap.width(), self.pixmap.height());
        if rect.is_empty() || delta_y == 0 {
            return DirtyRect::empty();
        }
        let abs_dy = delta_y.unsigned_abs();
        if abs_dy >= rect.height {
            return rect;
        }
        let stride = self.pixmap.width() as usize;
        let pixels = self.pixmap.pixels_mut();
        let x0 = rect.x as usize;
        let w = rect.width as usize;
        let y0 = rect.y as usize;
        let copy_rows = (rect.height - abs_dy) as usize;
        let dy = abs_dy as usize;
        if delta_y > 0 {
            for r in 0..copy_rows {
                let src_start = (y0 + dy + r) * stride + x0;
                let dst_start = (y0 + r) * stride + x0;
                pixels.copy_within(src_start..src_start + w, dst_start);
            }
            DirtyRect {
                x: rect.x,
                y: rect.bottom() - abs_dy,
                width: rect.width,
                height: abs_dy,
            }
        } else {
            for r in (0..copy_rows).rev() {
                let src_start = (y0 + r) * stride + x0;
                let dst_start = (y0 + dy + r) * stride + x0;
                pixels.copy_within(src_start..src_start + w, dst_start);
            }
            DirtyRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: abs_dy,
            }
        }
    }
}
