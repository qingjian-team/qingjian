//! 8 位覆盖率遮罩混合：普通字形 / 阴影遮罩、合并 gamma 查找表、九宫格拉伸遮罩与不透明内区跳过。

use tiny_skia::PremultipliedColorU8;

use super::clip::Clip;
use super::{Canvas, source_over};
use crate::color::{Color, mul_u8};

impl Canvas {
    /// 8 位覆盖率遮罩（普通字形、阴影）按颜色叠上来。
    pub fn blend_mask(
        &mut self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        data: &[u8],
        color: Color,
    ) {
        let table = premultiply_table(color);
        self.blend_mask_inner(x, y, width, height, data, &table, None, color);
    }

    /// 8 位覆盖率遮罩经 `gamma` 表校正后按颜色叠上来：省掉逐字形分配临时遮罩缓冲。
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn blend_mask_gamma(
        &mut self,
        (x, y): (i32, i32),
        (width, height): (u32, u32),
        data: &[u8],
        gamma: &[u8; 256],
        table: &[PremultipliedColorU8; 256],
        color: Color,
    ) {
        self.blend_mask_inner(x, y, width, height, data, table, Some(gamma), color);
    }

    /// 8 位覆盖率遮罩（支持九宫格行列拉伸与跳过将被不透明内容盖住的矩形区）按颜色叠上来。
    ///
    /// `slice` 为 `(split_x, repeat_x, split_y, repeat_y)`：`repeat_*` 为 0 时退化为普通遮罩；
    /// `skip` 是画布坐标系里马上会被不透明填充盖掉的整数矩形 `(left, top, right, bottom)`，跳过以省像素混合。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn blend_mask_sliced(
        &mut self,
        x: i32,
        y: i32,
        mask_size: (u32, u32),
        slice: (u32, u32, u32, u32),
        data: &[u8],
        color: Color,
        skip: Option<(i32, i32, i32, i32)>,
    ) {
        let (mask_w, mask_h) = (mask_size.0 as usize, mask_size.1 as usize);
        let (split_x, repeat_x, split_y, repeat_y) = (
            slice.0 as usize,
            slice.1 as usize,
            slice.2 as usize,
            slice.3 as usize,
        );
        if repeat_x == 0 && repeat_y == 0 && skip.is_none() {
            self.blend_mask(x, y, mask_size.0, mask_size.1, data, color);
            return;
        }
        let total_w = mask_w + repeat_x;
        let total_h = mask_h + repeat_y;
        let (left, top, right, bottom) = self.bounds();
        let canvas_width = self.pixmap.width() as usize;
        let col_start = (left - x).max(0) as usize;
        let col_end = (total_w as i32).min(right - x).max(0) as usize;
        if col_start >= col_end {
            return;
        }
        let row_start = (top - y).max(0) as usize;
        let row_end = (total_h as i32).min(bottom - y).max(0) as usize;
        let table = premultiply_table(color);
        let was_empty = self.empty;
        self.empty = false;
        let area = (
            x + col_start as i32,
            y + row_start as i32,
            x + col_end as i32,
            y + row_end as i32,
        );
        let shaped = self.clips.last().filter(|clip| clip.covers_partially(area));
        let pixels = self.pixmap.pixels_mut();
        for dy in row_start..row_end {
            let py = y + dy as i32;
            let sy = if dy < split_y {
                dy
            } else if dy <= split_y + repeat_y {
                split_y
            } else {
                dy - repeat_y
            };
            let Some(line) = data.get(sy * mask_w..(sy + 1) * mask_w) else {
                return;
            };
            let base = py as usize * canvas_width;
            let (ranges, count) = split_skip(col_start, col_end, x, py, skip);
            for &(r0, r1) in &ranges[..count] {
                if let Some(clip) = shaped {
                    blend_sliced_span_clipped(
                        pixels, base, x, py, r0, r1, line, split_x, repeat_x, &table, clip,
                    );
                } else if was_empty {
                    write_sliced_span_empty(
                        pixels, base, x, r0, r1, line, split_x, repeat_x, &table,
                    );
                } else {
                    blend_sliced_span(pixels, base, x, r0, r1, line, split_x, repeat_x, &table);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn blend_mask_inner(
        &mut self,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        data: &[u8],
        table: &[PremultipliedColorU8; 256],
        gamma: Option<&[u8; 256]>,
        color: Color,
    ) {
        // 按行裁到画布（与裁剪区）内，逐像素的算法与 blend_pixel 相同（结果逐位一致），只是省掉每个像素的越界检查
        let (left, top, right, bottom) = self.bounds();
        let canvas_width = self.pixmap.width() as usize;
        let col_start = (left - x).max(0) as usize;
        let col_end = (width as i32).min(right - x).max(0) as usize;
        if col_start >= col_end {
            return;
        }
        let row_start = (top - y).max(0) as usize;
        let row_end = (height as i32).min(bottom - y).max(0) as usize;
        if row_start >= row_end {
            return;
        }
        let w = width as usize;
        let was_empty = self.empty;
        self.empty = false;
        let area = (
            x + col_start as i32,
            y + row_start as i32,
            x + col_end as i32,
            y + row_end as i32,
        );
        let shaped = self.clips.last().filter(|clip| clip.covers_partially(area));
        let pixels = self.pixmap.pixels_mut();
        match shaped {
            None if was_empty => {
                for row in row_start..row_end {
                    let py = y + row as i32;
                    let Some(line) = data.get(row * w..(row + 1) * w) else {
                        return;
                    };
                    let dst_row = &mut pixels[py as usize * canvas_width
                        + (x + col_start as i32) as usize
                        ..py as usize * canvas_width + (x + col_end as i32) as usize];
                    let src_row = &line[col_start..col_end];
                    for (dst, &coverage) in dst_row.iter_mut().zip(src_row) {
                        if coverage != 0 {
                            *dst = table[coverage as usize];
                        }
                    }
                }
            }
            None => {
                for row in row_start..row_end {
                    let py = y + row as i32;
                    let Some(line) = data.get(row * w..(row + 1) * w) else {
                        return;
                    };
                    let dst_row = &mut pixels[py as usize * canvas_width
                        + (x + col_start as i32) as usize
                        ..py as usize * canvas_width + (x + col_end as i32) as usize];
                    let src_row = &line[col_start..col_end];
                    blend_row_unclipped(dst_row, src_row, table);
                }
            }
            Some(clip) => {
                // 带圆角裁剪时需要先乘裁剪覆盖率再预乘（与先 gamma 再裁顺序一致，结果逐位一致）
                let clip_table = if gamma.is_some() {
                    Some(premultiply_table(color))
                } else {
                    None
                };
                let lut = clip_table.as_ref().unwrap_or(table);
                for row in row_start..row_end {
                    let py = y + row as i32;
                    let Some(line) = data.get(row * w..(row + 1) * w) else {
                        return;
                    };
                    let base = py as usize * canvas_width;
                    for col in col_start..col_end {
                        let raw = line[col];
                        let mapped = gamma.map_or(raw, |g| g[raw as usize]);
                        let coverage = mul_u8(mapped, clip.coverage(x + col as i32, py));
                        if coverage == 0 {
                            continue;
                        }
                        let dst = &mut pixels[base + (x + col as i32) as usize];
                        let src = lut[coverage as usize];
                        if dst.alpha() == 0 || src.alpha() == 255 {
                            *dst = src;
                        } else {
                            *dst = source_over(src, *dst);
                        }
                    }
                }
            }
        }
    }
}

/// 覆盖率 → 预乘颜色查找表（同 Skia 的 A8 遮罩），放栈上避免逐字形堆分配。
pub(crate) fn premultiply_table(color: Color) -> [PremultipliedColorU8; 256] {
    std::array::from_fn(|c| color.premultiplied(c as u8))
}

/// 覆盖率 → gamma 校正 → 预乘颜色合并查找表。
#[cfg(not(target_os = "ios"))]
pub(crate) fn premultiply_table_gamma(
    color: Color,
    gamma: &[u8; 256],
) -> [PremultipliedColorU8; 256] {
    std::array::from_fn(|c| color.premultiplied(gamma[c]))
}

/// 把 `[col_start..col_end]` 扣掉 `skip` 在这一行盖住的那一段，最多返回两段。
fn split_skip(
    col_start: usize,
    col_end: usize,
    x: i32,
    py: i32,
    skip: Option<(i32, i32, i32, i32)>,
) -> ([(usize, usize); 2], usize) {
    let Some((sx0, sy0, sx1, sy1)) = skip else {
        return ([(col_start, col_end), (0, 0)], 1);
    };
    if py < sy0 || py >= sy1 {
        return ([(col_start, col_end), (0, 0)], 1);
    }
    let cut_left = (sx0 - x).clamp(col_start as i32, col_end as i32) as usize;
    let cut_right = (sx1 - x).clamp(col_start as i32, col_end as i32) as usize;
    if cut_left >= cut_right {
        return ([(col_start, col_end), (0, 0)], 1);
    }
    let mut out = [(0, 0); 2];
    let mut count = 0;
    if col_start < cut_left {
        out[count] = (col_start, cut_left);
        count += 1;
    }
    if cut_right < col_end {
        out[count] = (cut_right, col_end);
        count += 1;
    }
    (out, count)
}

/// 空画布快路径：目标全透明，中间拉伸段直接 `fill`，左右段直接查表写入。
#[allow(clippy::too_many_arguments)]
fn write_sliced_span_empty(
    pixels: &mut [PremultipliedColorU8],
    base: usize,
    x: i32,
    r0: usize,
    r1: usize,
    line: &[u8],
    split_x: usize,
    repeat_x: usize,
    table: &[PremultipliedColorU8; 256],
) {
    let mid_end = split_x + repeat_x + 1;
    let left_end = r1.min(split_x);
    if r0 < left_end {
        let dst =
            &mut pixels[base + (x + r0 as i32) as usize..base + (x + left_end as i32) as usize];
        for (pixel, &coverage) in dst.iter_mut().zip(&line[r0..left_end]) {
            if coverage != 0 {
                *pixel = table[coverage as usize];
            }
        }
    }
    let mid_start = r0.max(split_x);
    let mid_stop = r1.min(mid_end);
    if mid_start < mid_stop {
        let coverage = line[split_x];
        if coverage != 0 {
            let dst = &mut pixels
                [base + (x + mid_start as i32) as usize..base + (x + mid_stop as i32) as usize];
            dst.fill(table[coverage as usize]);
        }
    }
    let right_start = r0.max(mid_end);
    if right_start < r1 {
        let dst =
            &mut pixels[base + (x + right_start as i32) as usize..base + (x + r1 as i32) as usize];
        for (pixel, &coverage) in dst
            .iter_mut()
            .zip(&line[right_start - repeat_x..r1 - repeat_x])
        {
            if coverage != 0 {
                *pixel = table[coverage as usize];
            }
        }
    }
}

/// 混合一行里 `[r0..r1]` 的九宫格拉伸遮罩（无圆角裁剪快路径）。
#[allow(clippy::too_many_arguments)]
fn blend_sliced_span(
    pixels: &mut [PremultipliedColorU8],
    base: usize,
    x: i32,
    r0: usize,
    r1: usize,
    line: &[u8],
    split_x: usize,
    repeat_x: usize,
    table: &[PremultipliedColorU8; 256],
) {
    let mid_end = split_x + repeat_x + 1;
    let left_end = r1.min(split_x);
    if r0 < left_end {
        let dst =
            &mut pixels[base + (x + r0 as i32) as usize..base + (x + left_end as i32) as usize];
        let src = &line[r0..left_end];
        blend_row_unclipped(dst, src, table);
    }
    let mid_start = r0.max(split_x);
    let mid_stop = r1.min(mid_end);
    if mid_start < mid_stop {
        let coverage = line[split_x];
        if coverage != 0 {
            let src = table[coverage as usize];
            let dst = &mut pixels
                [base + (x + mid_start as i32) as usize..base + (x + mid_stop as i32) as usize];
            if src.alpha() == 255 {
                dst.fill(src);
            } else {
                for pixel in dst {
                    if pixel.alpha() == 0 {
                        *pixel = src;
                    } else {
                        *pixel = source_over(src, *pixel);
                    }
                }
            }
        }
    }
    let right_start = r0.max(mid_end);
    if right_start < r1 {
        let dst =
            &mut pixels[base + (x + right_start as i32) as usize..base + (x + r1 as i32) as usize];
        let src = &line[right_start - repeat_x..r1 - repeat_x];
        blend_row_unclipped(dst, src, table);
    }
}

#[inline]
fn blend_row_unclipped(
    dst: &mut [PremultipliedColorU8],
    src: &[u8],
    table: &[PremultipliedColorU8; 256],
) {
    for (pixel, &coverage) in dst.iter_mut().zip(src) {
        if coverage == 0 {
            continue;
        }
        let color = table[coverage as usize];
        if pixel.alpha() == 0 || color.alpha() == 255 {
            *pixel = color;
        } else {
            *pixel = source_over(color, *pixel);
        }
    }
}

/// 混合一行里 `[r0..r1]` 的九宫格拉伸遮罩（带圆角裁剪）。
#[allow(clippy::too_many_arguments)]
fn blend_sliced_span_clipped(
    pixels: &mut [PremultipliedColorU8],
    base: usize,
    x: i32,
    py: i32,
    r0: usize,
    r1: usize,
    line: &[u8],
    split_x: usize,
    repeat_x: usize,
    table: &[PremultipliedColorU8; 256],
    clip: &Clip,
) {
    let mid_end = split_x + repeat_x;
    for col in r0..r1 {
        let sx = if col < split_x {
            col
        } else if col <= mid_end {
            split_x
        } else {
            col - repeat_x
        };
        let coverage = mul_u8(line[sx], clip.coverage(x + col as i32, py));
        if coverage == 0 {
            continue;
        }
        let dst = &mut pixels[base + (x + col as i32) as usize];
        let src = table[coverage as usize];
        if dst.alpha() == 0 || src.alpha() == 255 {
            *dst = src;
        } else {
            *dst = source_over(src, *dst);
        }
    }
}
