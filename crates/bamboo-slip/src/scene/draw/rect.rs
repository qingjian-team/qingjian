//! 画一个盒子：填充（纯色 / 渐变 / 图片 / SVG）再画内侧边框。

use tiny_skia::{
    BlendMode, FilterQuality, GradientStop, IntRect, LinearGradient, Mask, Pattern, Point,
    RadialGradient, Rect, Shader, SpreadMode, Transform,
};

use crate::canvas::{Canvas, round_rect};
use crate::color::Color;
use crate::scene::{BoxPaint, Fill, NineSlice, SliceRepeat};

/// 在 `(x, y, width, height)`（像素）画 `paint`。
pub(in crate::scene) fn draw_box(
    canvas: &mut Canvas,
    rect: (f32, f32, f32, f32),
    paint: &BoxPaint,
) {
    let (x, y, width, height) = rect;
    let radius = paint.radius;
    match &paint.fill {
        Some(Fill::Solid(color)) if radius > 0.0 => {
            canvas.fill_round_rect(x, y, width, height, radius, *color);
        }
        Some(Fill::Solid(color)) => canvas.fill_rect(x, y, width, height, *color),
        Some(Fill::Cutout(color)) => {
            if let Some(path) = round_rect(x, y, width, height, radius) {
                canvas.fill_path(&path, *color, BlendMode::Source);
            }
        }
        Some(Fill::Linear { angle, stops }) => {
            if let (Some(path), Some(shader)) = (
                round_rect(x, y, width, height, radius),
                linear(rect, *angle, stops),
            ) {
                canvas.fill_path_with(&path, shader, None);
            }
        }
        Some(Fill::Radial { center, stops }) => {
            if let (Some(path), Some(shader)) = (
                round_rect(x, y, width, height, radius),
                radial(rect, *center, stops),
            ) {
                canvas.fill_path_with(&path, shader, None);
            }
        }
        Some(Fill::Image {
            pixmap,
            slice,
            pixels_per_px,
        }) => {
            let mask = corner_mask(canvas, rect, radius);
            match slice {
                Some(slice) => {
                    nine_slice(canvas, rect, pixmap, *slice, *pixels_per_px, mask.as_ref())
                }
                None => stretch(canvas, rect, pixmap, mask.as_ref()),
            }
        }
        Some(Fill::Svg {
            image,
            slice,
            px_per_unit,
        }) => {
            let mask = corner_mask(canvas, rect, radius);
            match slice {
                // 九宫格按原始尺寸栅格，四角按倍数原样贴；切边从 SVG 单位换成栅格像素
                Some(slice) => {
                    let (svg_width, svg_height) = image.size();
                    let raster = image.raster(
                        (svg_width * px_per_unit).round() as u32,
                        (svg_height * px_per_unit).round() as u32,
                    );
                    if let Some(pixmap) = raster {
                        let per_unit = pixmap.width() as f32 / svg_width;
                        let slice = NineSlice {
                            edges: slice.edges.map(|edge| edge * per_unit),
                            ..*slice
                        };
                        nine_slice(canvas, rect, &pixmap, slice, 1.0, mask.as_ref());
                    }
                }
                // 拉伸直接按盒子的像素尺寸栅格，不经过位图缩放
                None => {
                    if let Some(pixmap) = image.raster(width.round() as u32, height.round() as u32)
                    {
                        stretch(canvas, rect, &pixmap, mask.as_ref());
                    }
                }
            }
        }
        None => {}
    }
    if let Some((line, color)) = paint.border
        && line > 0.0
        && let Some(path) = round_rect(
            x + line / 2.0,
            y + line / 2.0,
            width - line,
            height - line,
            (radius - line / 2.0).max(0.0),
        )
    {
        canvas.stroke_path(&path, line, color);
    }
}

fn gradient_stops(stops: &[(Color, f32)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|(color, position)| GradientStop::new(*position, color.to_skia()))
        .collect()
}

/// CSS 式线性渐变：渐变线过盒子中心，长度让两端正好碰到对角。
fn linear(
    rect: (f32, f32, f32, f32),
    angle: f32,
    stops: &[(Color, f32)],
) -> Option<Shader<'static>> {
    let (x, y, width, height) = rect;
    let radians = angle.to_radians();
    let (dx, dy) = (radians.sin(), -radians.cos());
    let half = (width * dx.abs() + height * dy.abs()) / 2.0;
    let (cx, cy) = (x + width / 2.0, y + height / 2.0);
    LinearGradient::new(
        Point::from_xy(cx - dx * half, cy - dy * half),
        Point::from_xy(cx + dx * half, cy + dy * half),
        gradient_stops(stops),
        SpreadMode::Pad,
        Transform::identity(),
    )
}

/// 径向渐变：圆心按比例，半径到最远的角。
fn radial(
    rect: (f32, f32, f32, f32),
    center: [f32; 2],
    stops: &[(Color, f32)],
) -> Option<Shader<'static>> {
    let (x, y, width, height) = rect;
    let (cx, cy) = (x + width * center[0], y + height * center[1]);
    let radius = [
        (x, y),
        (x + width, y),
        (x, y + height),
        (x + width, y + height),
    ]
    .into_iter()
    .map(|(px, py)| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt())
    .fold(0.0_f32, f32::max);
    let center = Point::from_xy(cx, cy);
    RadialGradient::new(
        center,
        0.0,
        center,
        radius,
        gradient_stops(stops),
        SpreadMode::Pad,
        Transform::identity(),
    )
}

/// 圆角框裁图片用的遮罩；没有圆角为 `None`。
fn corner_mask(canvas: &Canvas, rect: (f32, f32, f32, f32), radius: f32) -> Option<Mask> {
    let (x, y, width, height) = rect;
    (radius > 0.0)
        .then(|| round_rect(x, y, width, height, radius))
        .flatten()
        .and_then(|path| canvas.mask(&path))
}

/// 整张图拉伸到盒子。
fn stretch(
    canvas: &mut Canvas,
    rect: (f32, f32, f32, f32),
    pixmap: &tiny_skia::Pixmap,
    mask: Option<&Mask>,
) {
    let (x, y, width, height) = rect;
    let (image_width, image_height) = (pixmap.width() as f32, pixmap.height() as f32);
    let transform = Transform::from_row(width / image_width, 0.0, 0.0, height / image_height, x, y);
    fill_cell(canvas, (x, y, width, height), pixmap, transform, mask);
}

/// 九宫格：四角原样（按倍数缩放），四边沿一个方向、中间两个方向铺满（拉伸或按整块平铺）。
fn nine_slice(
    canvas: &mut Canvas,
    rect: (f32, f32, f32, f32),
    pixmap: &tiny_skia::Pixmap,
    slice: NineSlice,
    pixels_per_px: f32,
    mask: Option<&Mask>,
) {
    let (x, y, width, height) = rect;
    let (image_width, image_height) = (pixmap.width() as f32, pixmap.height() as f32);
    let [top, right, bottom, left] = slice.edges;
    let per = pixels_per_px.max(f32::EPSILON);
    // 源（图片像素）与目标（画布像素）的四条分割线；目标四角按倍数，放不下时压缩到盒子里。
    // 内部两条目标分割线取整像素：相邻两块各自抗锯齿会在接缝留一道 alpha 不满的缝，底下有投影就透出来
    let source_x = [0.0, left, image_width - right, image_width];
    let source_y = [0.0, top, image_height - bottom, image_height];
    let shrink_x = ((left + right) / per / width).max(1.0);
    let shrink_y = ((top + bottom) / per / height).max(1.0);
    let target_x = [
        x,
        (x + left / per / shrink_x).round(),
        (x + width - right / per / shrink_x).round(),
        x + width,
    ];
    let target_y = [
        y,
        (y + top / per / shrink_y).round(),
        (y + height - bottom / per / shrink_y).round(),
        y + height,
    ];
    for row in 0..3 {
        for column in 0..3 {
            let (sx0, sx1) = (source_x[column], source_x[column + 1]);
            let (sy0, sy1) = (source_y[row], source_y[row + 1]);
            let (tx0, tx1) = (target_x[column], target_x[column + 1]);
            let (ty0, ty1) = (target_y[row], target_y[row + 1]);
            if sx1 <= sx0 || sy1 <= sy0 || tx1 <= tx0 || ty1 <= ty0 {
                continue;
            }
            // 这一格在原图里是单一颜色（Skia 画九宫格时的「固定颜色格」）：纯色填，不做图片采样
            if let Some(color) = uniform_color(pixmap, (sx0, sy0, sx1, sy1)) {
                if let Some(rect) = Rect::from_xywh(tx0, ty0, tx1 - tx0, ty1 - ty0) {
                    let path = tiny_skia::PathBuilder::from_rect(rect);
                    let paint = tiny_skia::Paint {
                        shader: Shader::SolidColor(color),
                        anti_alias: true,
                        ..tiny_skia::Paint::default()
                    };
                    canvas.fill_path_paint(&path, &paint, mask);
                }
                continue;
            }
            if slice.repeat == SliceRepeat::Round && (row == 1 || column == 1) {
                // 平铺块的原始大小跟四角同一倍数：横向的块按纵向的倍数，保持图案不变形
                let tile_width = if column == 1 {
                    round_tile(tx1 - tx0, (sx1 - sx0) / per / shrink_y)
                } else {
                    tx1 - tx0
                };
                let tile_height = if row == 1 {
                    round_tile(ty1 - ty0, (sy1 - sy0) / per / shrink_x)
                } else {
                    ty1 - ty0
                };
                if tile_cell(
                    canvas,
                    (tx0, ty0, tx1 - tx0, ty1 - ty0),
                    pixmap,
                    (sx0, sy0, sx1, sy1),
                    (tile_width, tile_height),
                    mask,
                ) {
                    continue;
                }
            }
            let scale_x = (tx1 - tx0) / (sx1 - sx0);
            let scale_y = (ty1 - ty0) / (sy1 - sy0);
            let transform = Transform::from_row(
                scale_x,
                0.0,
                0.0,
                scale_y,
                tx0 - sx0 * scale_x,
                ty0 - sy0 * scale_y,
            );
            fill_cell(
                canvas,
                (tx0, ty0, tx1 - tx0, ty1 - ty0),
                pixmap,
                transform,
                mask,
            );
        }
    }
}

/// 长 `length` 的一段铺原始长 `natural` 的块：块数取最接近的整数（至少一块），返回每块的实际长度。
fn round_tile(length: f32, natural: f32) -> f32 {
    if natural <= 0.0 {
        return length;
    }
    length / (length / natural).round().max(1.0)
}

/// 把原图 `source`（图片像素）这块按 `tile` 大小平铺满 `cell`，从格子左上角起铺。
/// 这块里放不下一个整像素时不画，返回 `false`，由调用方改用拉伸。
fn tile_cell(
    canvas: &mut Canvas,
    cell: (f32, f32, f32, f32),
    pixmap: &tiny_skia::Pixmap,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    (tile_width, tile_height): (f32, f32),
    mask: Option<&Mask>,
) -> bool {
    // 切线落在小数像素上时往里收到整像素：往外取会带进相邻一格的一行像素，平铺后变成一道道线
    let inward = |low: f32, high: f32, limit: u32| {
        let (low, high) = (low.ceil().max(0.0), high.floor().min(limit as f32));
        (high > low).then_some((low as u32, high as u32))
    };
    let (Some((x0, x1)), Some((y0, y1))) = (
        inward(x0, x1, pixmap.width()),
        inward(y0, y1, pixmap.height()),
    ) else {
        return false;
    };
    let Some(rect) = Rect::from_xywh(cell.0, cell.1, cell.2, cell.3) else {
        return true;
    };
    // 整张图都是这一块（不写切边的平铺）时直接用原图，省掉每次重画的整图复制
    let whole = (x0, y0, x1, y1) == (0, 0, pixmap.width(), pixmap.height());
    let cropped;
    let tile = if whole {
        pixmap.as_ref()
    } else {
        let Some(crop) = IntRect::from_ltrb(x0 as i32, y0 as i32, x1 as i32, y1 as i32)
            .and_then(|rect| pixmap.clone_rect(rect))
        else {
            return false;
        };
        cropped = crop;
        cropped.as_ref()
    };
    let transform = Transform::from_row(
        tile_width / tile.width() as f32,
        0.0,
        0.0,
        tile_height / tile.height() as f32,
        cell.0,
        cell.1,
    );
    let shader = Pattern::new(
        tile,
        SpreadMode::Repeat,
        FilterQuality::Bilinear,
        1.0,
        transform,
    );
    canvas.fill_path_with(&tiny_skia::PathBuilder::from_rect(rect), shader, mask);
    true
}

/// 原图 `(x0, y0, x1, y1)` 这块（图片像素，取整到整像素）所有像素同色时返回那个颜色。
fn uniform_color(
    pixmap: &tiny_skia::Pixmap,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
) -> Option<tiny_skia::Color> {
    let (x0, y0) = (x0.floor() as u32, y0.floor() as u32);
    let (x1, y1) = (
        (x1.ceil() as u32).min(pixmap.width()),
        (y1.ceil() as u32).min(pixmap.height()),
    );
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let pixels = pixmap.pixels();
    let width = pixmap.width() as usize;
    let first = pixels[y0 as usize * width + x0 as usize];
    let same = (y0..y1).all(|y| {
        pixels[y as usize * width + x0 as usize..y as usize * width + x1 as usize]
            .iter()
            .all(|pixel| *pixel == first)
    });
    let color = first.demultiply();
    same.then(|| {
        tiny_skia::Color::from_rgba8(color.red(), color.green(), color.blue(), color.alpha())
    })
}

/// 用图片图案填一块矩形。
fn fill_cell(
    canvas: &mut Canvas,
    cell: (f32, f32, f32, f32),
    pixmap: &tiny_skia::Pixmap,
    transform: Transform,
    mask: Option<&Mask>,
) {
    let (x, y, width, height) = cell;
    let Some(rect) = Rect::from_xywh(x, y, width, height) else {
        return;
    };
    let shader = Pattern::new(
        pixmap.as_ref(),
        SpreadMode::Pad,
        FilterQuality::Bilinear,
        1.0,
        transform,
    );
    canvas.fill_path_with(&tiny_skia::PathBuilder::from_rect(rect), shader, mask);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutout_replaces_what_is_below_instead_of_blending() {
        let mut canvas = Canvas::new(2, 1).unwrap();
        canvas.fill_rect(0.0, 0.0, 2.0, 1.0, Color::rgb(255, 255, 255));
        let paint = BoxPaint {
            fill: Some(Fill::Cutout(Color::gray(0, 0))),
            border: None,
            radius: 0.0,
        };
        draw_box(&mut canvas, (0.0, 0.0, 1.0, 1.0), &paint);
        let pixmap = canvas.into_pixmap();
        assert_eq!(pixmap.pixel(0, 0).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(1, 0).unwrap().alpha(), 255);
    }

    #[test]
    fn round_repeats_whole_tiles_instead_of_stretching() {
        // 4×1 的图：左两格红、右两格蓝；铺到 12 像素宽正好三块
        let mut image = tiny_skia::Pixmap::new(4, 1).unwrap();
        for (x, color) in [(0, 0xff0000), (1, 0xff0000), (2, 0x0000ff), (3, 0x0000ff)] {
            image.pixels_mut()[x] =
                tiny_skia::ColorU8::from_rgba((color >> 16) as u8, 0, color as u8, 255)
                    .premultiply();
        }
        let draw = |repeat| {
            let mut canvas = Canvas::new(12, 1).unwrap();
            let slice = NineSlice {
                edges: [0.0; 4],
                repeat,
            };
            nine_slice(&mut canvas, (0.0, 0.0, 12.0, 1.0), &image, slice, 1.0, None);
            canvas.into_pixmap()
        };
        let red = |pixmap: &tiny_skia::Pixmap, x| pixmap.pixel(x, 0).unwrap().red() > 200;
        let round = draw(SliceRepeat::Round);
        assert!([0, 1, 4, 5, 8, 9].iter().all(|&x| red(&round, x)));
        assert!([2, 3, 6, 7, 10, 11].iter().all(|&x| !red(&round, x)));
        let stretch = draw(SliceRepeat::Stretch);
        assert!(!red(&stretch, 9));
    }

    #[test]
    fn round_never_repeats_pixels_of_the_neighbouring_cell() {
        // 3×5 的图：上下两行黑、中间三行透明；切线落在 0.4 像素处，中间平铺时不能带进黑行
        let mut image = tiny_skia::Pixmap::new(3, 5).unwrap();
        for y in [0, 4] {
            for x in 0..3 {
                image.pixels_mut()[y * 3 + x] =
                    tiny_skia::ColorU8::from_rgba(0, 0, 0, 255).premultiply();
            }
        }
        let mut canvas = Canvas::new(3, 40).unwrap();
        let slice = NineSlice {
            edges: [0.4, 0.0, 0.4, 0.0],
            repeat: SliceRepeat::Round,
        };
        nine_slice(&mut canvas, (0.0, 0.0, 3.0, 40.0), &image, slice, 1.0, None);
        let pixmap = canvas.into_pixmap();
        assert!((3..37).all(|y| pixmap.pixel(1, y).unwrap().alpha() < 8));
    }

    #[test]
    fn round_falls_back_to_stretch_when_no_whole_pixel_fits() {
        // 右切边 0.4 像素：右边那一列放不下整像素，改用拉伸也要画出来
        let mut image = tiny_skia::Pixmap::new(4, 1).unwrap();
        image.fill(tiny_skia::Color::from_rgba8(0, 0, 255, 255));
        let mut canvas = Canvas::new(40, 1).unwrap();
        let slice = NineSlice {
            edges: [0.0, 0.4, 0.0, 0.0],
            repeat: SliceRepeat::Round,
        };
        nine_slice(&mut canvas, (0.0, 0.0, 40.0, 1.0), &image, slice, 0.1, None);
        let pixmap = canvas.into_pixmap();
        assert!((0..40).all(|x| pixmap.pixel(x, 0).unwrap().alpha() > 200));
    }

    #[test]
    fn round_picks_nearest_whole_count() {
        assert_eq!(round_tile(13.0, 4.0), 13.0 / 3.0);
        assert_eq!(round_tile(3.0, 8.0), 3.0);
        assert_eq!(round_tile(10.0, 0.0), 10.0);
    }
}
