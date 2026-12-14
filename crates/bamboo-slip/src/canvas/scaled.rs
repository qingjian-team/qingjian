//! 图片按轴对齐的缩放加平移铺进矩形：主题背景、九宫格与平铺都走这里。
//!
//! 只有缩放加平移时，每一列、每一行的采样位置与权重各算一次，逐像素只剩四次取样和整数插值。
//! 整窗的背景图在窗口尺寸一变时要整张重画，走的就是这里。

use tiny_skia::{Mask, PixmapRef};

use super::{Canvas, bands, clip_mask};

/// 一列（或一行）的采样：两个相邻源像素、后一个的权重（0–256）、这一列落在矩形里的覆盖率（0–255）。
#[derive(Clone, Copy)]
struct Tap {
    near: usize,

    far: usize,

    /// `far` 的权重，256 为全取 `far`。
    weight: u32,

    coverage: u32,
}

/// 画布第 `pixel` 列（行）的采样：中心点映射回图片坐标，按双线性取左右两个像素；`repeat` 时越界的回绕，否则取边上的像素。
fn tap(
    pixel: i32,
    (start, end): (f32, f32),
    scale: f32,
    offset: f32,
    size: u32,
    repeat: bool,
) -> Tap {
    let source = (pixel as f32 + 0.5 - offset) / scale - 0.5;
    let floor = source.floor();
    let weight = ((source - floor) * 256.0).round() as u32;
    let size = i64::from(size);
    let wrap = |index: i64| {
        if repeat {
            index.rem_euclid(size) as usize
        } else {
            index.clamp(0, size - 1) as usize
        }
    };
    let left = pixel as f32;
    let covered = ((left + 1.0).min(end) - left.max(start)).clamp(0.0, 1.0);
    Tap {
        near: wrap(floor as i64),
        far: wrap(floor as i64 + 1),
        weight,
        coverage: (covered * 255.0).round() as u32,
    }
}

/// 每个通道乘 `k / 255`，舍入与 [`crate::color::mul_u8`] 相同；两个通道一组各占 16 位，不会溢到隔壁。
#[inline(always)]
fn scale(pixel: u32, k: u32) -> u32 {
    let rb = (pixel & 0x00ff_00ff) * k + 0x007f_007f;
    let rb = ((rb + 0x0001_0001 + ((rb >> 8) & 0x00ff_00ff)) >> 8) & 0x00ff_00ff;
    let ga = ((pixel >> 8) & 0x00ff_00ff) * k + 0x007f_007f;
    let ga = (ga + 0x0001_0001 + ((ga >> 8) & 0x00ff_00ff)) & 0xff00_ff00;
    rb | ga
}

/// `a`、`b` 两个像素按 `weight / 256` 插值（`weight` 是 `b` 的份额）。
#[inline(always)]
fn lerp(a: u32, b: u32, weight: u32) -> u32 {
    let keep = 256 - weight;
    let rb = ((a & 0x00ff_00ff) * keep + (b & 0x00ff_00ff) * weight + 0x0080_0080) >> 8;
    let ga = ((a >> 8) & 0x00ff_00ff) * keep + ((b >> 8) & 0x00ff_00ff) * weight + 0x0080_0080;
    (rb & 0x00ff_00ff) | (ga & 0xff00_ff00)
}

impl Canvas {
    /// 图片铺满矩形 `rect`（画布像素，可带小数）：图片像素 × `scale` + `offset` 落到画布上，双线性采样，
    /// `repeat` 时按图片大小平铺，否则边缘像素往外延；`mask` 是调用方自己的遮罩（圆角裁切），与当前裁剪区取交集。
    pub fn fill_image(
        &mut self,
        rect: (f32, f32, f32, f32),
        image: PixmapRef,
        scale_by: (f32, f32),
        offset: (f32, f32),
        repeat: bool,
        mask: Option<&Mask>,
    ) {
        let (x, y, width, height) = rect;
        if width <= 0.0 || height <= 0.0 || scale_by.0 <= 0.0 || scale_by.1 <= 0.0 {
            return;
        }
        let edges = (x - 1.0, y - 1.0, x + width + 1.0, y + height + 1.0);
        let Some(mask) = clip_mask(&self.clips, mask, Some(edges)) else {
            return;
        };
        let (left, top, right, bottom) = self.bounds();
        let (x0, x1) = (
            (x.floor() as i32).max(left),
            ((x + width).ceil() as i32).min(right),
        );
        let (y0, y1) = (
            (y.floor() as i32).max(top),
            ((y + height).ceil() as i32).min(bottom),
        );
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.empty = false;
        let columns: Vec<Tap> = (x0..x1)
            .map(|px| {
                tap(
                    px,
                    (x, x + width),
                    scale_by.0,
                    offset.0,
                    image.width(),
                    repeat,
                )
            })
            .collect();
        let source = image.data();
        let source_width = image.width() as usize;
        let canvas_width = self.pixmap.width() as usize;
        let mask = mask.as_deref();
        let rows = y0 as usize..y1 as usize;
        // 各条自己留两行横向缩好的源像素（源行号、像素），相邻的画布行多半用同一对源行
        let paint = |range: std::ops::Range<usize>, band: &mut [u8]| {
            let mut upper: (usize, Vec<u32>) = (usize::MAX, vec![0; columns.len()]);
            let mut lower: (usize, Vec<u32>) = (usize::MAX, vec![0; columns.len()]);
            for (line_index, line) in band.chunks_mut(canvas_width * 4).enumerate() {
                let py = range.start + line_index;
                let row = tap(
                    py as i32,
                    (y, y + height),
                    scale_by.1,
                    offset.1,
                    image.height(),
                    repeat,
                );
                if row.coverage == 0 {
                    continue;
                }
                if upper.0 != row.near {
                    if lower.0 == row.near {
                        std::mem::swap(&mut upper, &mut lower);
                    } else {
                        resample_row(&mut upper, row.near, source, source_width, &columns);
                    }
                }
                if lower.0 != row.far {
                    resample_row(&mut lower, row.far, source, source_width, &columns);
                }
                let left = x0 as usize;
                let dst_row = &mut line[left * 4..(left + columns.len()) * 4];
                let mask_row = mask.map(|mask| {
                    let start = py * canvas_width + left;
                    &mask.data()[start..start + columns.len()]
                });
                if mask_row.is_none() && row.coverage == 255 {
                    blend_row(dst_row, &columns, &upper.1, &lower.1, row.weight);
                    continue;
                }
                let blended = dst_row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(columns.iter())
                    .zip(upper.1.iter().zip(&lower.1));
                for (index, ((dst, column), (&up, &down))) in blended.enumerate() {
                    let mut coverage = column.coverage * row.coverage;
                    if let Some(mask_row) = mask_row {
                        coverage = coverage * u32::from(mask_row[index]) / 255;
                    }
                    let coverage = (coverage + 127) / 255;
                    let src = scale(lerp(up, down, row.weight), coverage);
                    if src == 0 {
                        continue;
                    }
                    let old = u32::from_le_bytes(*dst);
                    let out = src + scale(old, 255 - (src >> 24));
                    *dst = out.to_le_bytes();
                }
            }
        };
        bands::split_rows(
            self.pixmap.data_mut(),
            canvas_width * 4,
            rows,
            columns.len(),
            paint,
        );
    }
}

/// 整行都在矩形里、没有遮罩时的混合：只有左右两端的列可能不满覆盖。
fn blend_row(dst_row: &mut [u8], columns: &[Tap], upper: &[u32], lower: &[u32], weight: u32) {
    let pixels = dst_row
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(columns)
        .zip(upper.iter().zip(lower));
    for ((dst, column), (&up, &down)) in pixels {
        let mut src = lerp(up, down, weight);
        if column.coverage != 255 {
            src = scale(src, column.coverage);
        }
        // 预乘下全透明就是全 0，盖上去不变
        if src == 0 {
            continue;
        }
        let old = u32::from_le_bytes(*dst);
        let out = src + scale(old, 255 - (src >> 24));
        *dst = out.to_le_bytes();
    }
}

/// 源图第 `index` 行按各列的采样横向缩到画布宽，存进 `row`。
fn resample_row(
    row: &mut (usize, Vec<u32>),
    index: usize,
    source: &[u8],
    source_width: usize,
    columns: &[Tap],
) {
    // 预乘 RGBA 读成 `u32`，alpha 在最高字节
    let line = source[index * source_width * 4..(index + 1) * source_width * 4]
        .as_chunks::<4>()
        .0;
    for (out, column) in row.1.iter_mut().zip(columns) {
        *out = lerp(
            u32::from_le_bytes(line[column.near]),
            u32::from_le_bytes(line[column.far]),
            column.weight,
        );
    }
    row.0 = index;
}

#[cfg(test)]
mod tests {
    use tiny_skia::{
        FilterQuality, Paint, Pattern, Pixmap, PremultipliedColorU8, Rect, SpreadMode, Transform,
    };

    use super::{lerp, scale};
    use crate::canvas::Canvas;
    use crate::color::mul_u8;

    /// 带透明度、各像素不同的测试图。
    fn checker(width: u32, height: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(width, height).unwrap();
        for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
            let a = (40 + index * 37 % 216) as u8;
            let channel = |seed: usize| mul_u8((seed * 53 % 256) as u8, a);
            *pixel = PremultipliedColorU8::from_rgba(
                channel(index),
                channel(index + 7),
                channel(index + 13),
                a,
            )
            .unwrap();
        }
        pixmap
    }

    fn reference(
        size: (u32, u32),
        rect: (f32, f32, f32, f32),
        image: &Pixmap,
        scale_by: (f32, f32),
        offset: (f32, f32),
        repeat: bool,
    ) -> Pixmap {
        let mut pixmap = Pixmap::new(size.0, size.1).unwrap();
        let transform = Transform::from_row(scale_by.0, 0.0, 0.0, scale_by.1, offset.0, offset.1);
        let spread = if repeat {
            SpreadMode::Repeat
        } else {
            SpreadMode::Pad
        };
        let paint = Paint {
            shader: Pattern::new(
                image.as_ref(),
                spread,
                FilterQuality::Bilinear,
                1.0,
                transform,
            ),
            anti_alias: true,
            ..Paint::default()
        };
        let (x, y, width, height) = rect;
        pixmap.fill_rect(
            Rect::from_xywh(x, y, width, height).unwrap(),
            &paint,
            Transform::identity(),
            None,
        );
        pixmap
    }

    /// 与通用着色管线比：内部像素只差插值的取整，边缘只差抗锯齿的量化。
    #[test]
    fn matches_the_shader_pipeline() {
        let image = checker(13, 9);
        let cases = [
            (
                (2.0, 3.0, 40.0, 30.0),
                (40.0 / 13.0, 30.0 / 9.0),
                (2.0, 3.0),
                false,
            ),
            ((1.3, 0.6, 37.4, 22.2), (2.9, 2.4), (1.3, 0.6), false),
            ((0.0, 0.0, 50.0, 40.0), (1.7, 1.7), (0.0, 0.0), true),
            ((3.5, 2.25, 20.0, 12.0), (0.8, 0.6), (3.5, 2.25), false),
        ];
        for (rect, scale_by, offset, repeat) in cases {
            let mut canvas = Canvas::new(56, 44).unwrap();
            canvas.fill_image(rect, image.as_ref(), scale_by, offset, repeat, None);
            let actual = canvas.into_pixmap();
            let expected = reference((56, 44), rect, &image, scale_by, offset, repeat);
            let (x, y, width, height) = rect;
            for py in 0..44 {
                for px in 0..56 {
                    let inside = px as f32 >= x.ceil()
                        && (px + 1) as f32 <= (x + width).floor()
                        && py as f32 >= y.ceil()
                        && (py + 1) as f32 <= (y + height).floor();
                    let a = actual.pixel(px, py).unwrap();
                    let b = expected.pixel(px, py).unwrap();
                    let worst = [
                        a.red().abs_diff(b.red()),
                        a.green().abs_diff(b.green()),
                        a.blue().abs_diff(b.blue()),
                        a.alpha().abs_diff(b.alpha()),
                    ]
                    .into_iter()
                    .max()
                    .unwrap();
                    let limit = if inside { 2 } else { 24 };
                    assert!(worst <= limit, "{rect:?} ({px}, {py}): {a:?} vs {b:?}");
                }
            }
        }
    }

    #[test]
    fn integer_math_stays_premultiplied() {
        let a = u32::from_le_bytes([200, 10, 90, 200]);
        let b = u32::from_le_bytes([0, 30, 5, 40]);
        for weight in [0, 1, 128, 255, 256] {
            let mixed = lerp(a, b, weight).to_le_bytes();
            assert!(mixed[..3].iter().all(|&c| c <= mixed[3]));
        }
        assert_eq!(lerp(a, b, 0), a);
        assert_eq!(lerp(a, b, 256), b);
        assert_eq!(scale(a, 255), a);
        assert_eq!(scale(a, 0), 0);
    }

    /// 整窗大的填充会切条并行；与按 100 行一条（不切）逐条画出来的逐字节相同，含圆角遮罩与半透明叠加。
    #[test]
    fn banded_fill_matches_strip_by_strip() {
        let image = checker(37, 23);
        let (width, height) = (1300, 900);
        let rect = (3.5, 2.25, 1290.0, 893.0);
        let scale_by = (1290.0 / 37.0, 893.0 / 23.0);
        let paint = |canvas: &mut Canvas| {
            canvas.fill_rect(
                0.0,
                0.0,
                width as f32,
                height as f32,
                crate::color::Color::rgba(30, 60, 90, 120),
            );
            let mask = crate::canvas::round_rect(rect.0, rect.1, rect.2, rect.3, 40.0)
                .and_then(|path| canvas.mask(&path));
            canvas.fill_image(
                rect,
                image.as_ref(),
                scale_by,
                (rect.0, rect.1),
                false,
                mask.as_ref(),
            );
        };
        let mut whole = Canvas::new(width, height).unwrap();
        paint(&mut whole);
        let mut strips = Canvas::new(width, height).unwrap();
        for top in (0..height).step_by(100) {
            strips.push_clip(0.0, top as f32, width as f32, 100.0, 0.0);
            paint(&mut strips);
            strips.pop_clip();
        }
        assert!(whole.into_pixmap() == strips.into_pixmap());
    }
}
