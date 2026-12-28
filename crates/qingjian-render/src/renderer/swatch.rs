//! `vcol` 的预览色块：在渲染器画好的位图上按主题圆角盖一块，带透明度的颜色与底图做
//! source-over 合成，边缘按 4×4 子采样做抗锯齿。位图是预乘 RGBA。

use super::Rendered;

/// 色块直径与距内容区右上角边距（点）。
const DIAMETER_PT: f32 = 14.0;
const MARGIN_PT: f32 = 7.0;

/// 在 [`Rendered`] 的内容区右上角画一个预览色块。
///
/// `corner` 是主题的面板圆角（点）：方角主题（墨岩）画方块的，圆角够大就接近圆点。
pub(super) fn paint(rendered: &mut Rendered, color: [u8; 4], corner: f32) {
    let scale = rendered.scale.max(0.5);
    let diameter = (DIAMETER_PT * scale).round().max(8.0) as u32;
    let margin = (MARGIN_PT * scale).round().max(3.0) as u32;
    let radius = (corner * scale).clamp(0.0, diameter as f32 / 2.0);
    let border = scale.max(1.0);
    let width = rendered.pixmap.width();
    let height = rendered.pixmap.height();
    let left = rendered
        .content_x
        .saturating_add(rendered.content_width)
        .saturating_sub(diameter + margin);
    let top = rendered.content_y.saturating_add(margin);
    let [r, g, b, _] = color;
    // 亮色块描深边、深色块描亮边，否则深色主题里的深色块会糊进候选窗底色。
    let luminance = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    let edge = if luminance > 140.0 {
        [0, 0, 0, 96]
    } else {
        [255, 255, 255, 120]
    };
    let stride = width as usize * 4;
    let size = diameter as f32;
    let data = rendered.pixmap.data_mut();
    for y in top..(top + diameter).min(height) {
        for x in left..(left + diameter).min(width) {
            // 4×4 子采样：内外两个圆角矩形分别累积分摊，边缘像素按覆盖比例混合。
            let mut fill = 0.0_f32;
            let mut outline = 0.0_f32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = (x - left) as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = (y - top) as f32 + (sy as f32 + 0.5) / 4.0;
                    if !inside(px, py, size, radius) {
                        continue;
                    }
                    if inside(px, py, size - 2.0 * border, (radius - border).max(0.0)) {
                        fill += 1.0 / 16.0;
                    } else {
                        outline += 1.0 / 16.0;
                    }
                }
            }
            if fill == 0.0 && outline == 0.0 {
                continue;
            }
            let offset = y as usize * stride + x as usize * 4;
            if let Some(pixel) = data.get_mut(offset..offset + 4) {
                if outline > 0.0 {
                    blend(pixel, edge, outline);
                }
                if fill > 0.0 {
                    blend(pixel, color, fill);
                }
            }
        }
    }
}

/// 圆角矩形：点落在 `size × size`、四角半径 `radius` 的范围内。
fn inside(x: f32, y: f32, size: f32, radius: f32) -> bool {
    if size <= 0.0 || x < 0.0 || y < 0.0 || x > size || y > size {
        return false;
    }
    if radius <= 0.0 {
        return true;
    }
    let cx = x.clamp(radius, size - radius);
    let cy = y.clamp(radius, size - radius);
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= radius * radius
}

/// 把不透明的源色 `source` 以 `coverage` 的覆盖比例 source-over 到预乘 RGBA 的 `pixel` 上。
fn blend(pixel: &mut [u8], source: [u8; 4], coverage: f32) {
    let sa = (f32::from(source[3]) / 255.0 * coverage).clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
    let da = f32::from(pixel[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    for (channel, value) in pixel.iter_mut().take(3).enumerate() {
        let source_premultiplied = f32::from(source[channel]) * sa;
        let destination_premultiplied = f32::from(*value) * (1.0 - sa);
        *value = (source_premultiplied + destination_premultiplied)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    pixel[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pixmap;

    fn rendered(width: u32, height: u32, background: [u8; 4], scale: f32) -> Rendered {
        let mut pixmap = Pixmap::new(width, height).unwrap();
        for pixel in pixmap.data_mut().as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&background);
        }
        Rendered {
            pixmap,
            content_x: 0,
            content_y: 0,
            content_width: width,
            content_height: height,
            scale,
            next_frame: None,
            hits: Vec::new(),
            material: None,
            preedit: None,
        }
    }

    #[test]
    fn translucent_swatch_blends_over_the_panel_instead_of_replacing_alpha() {
        let mut out = rendered(60, 60, [10, 20, 30, 255], 2.0);
        paint(&mut out, [255, 0, 0, 128], 0.0);
        let width = 60usize;
        let offset = (28 * width + 32) * 4;
        let pixel = &out.pixmap.data()[offset..offset + 4];
        // 中心像素完整覆盖：源红以 128/255 叠在底色上，结果仍然不透明。
        assert_eq!(pixel[3], 255, "半透明色不该把窗口那块变成半透明：{pixel:?}");
        let alpha = 128.0_f32 / 255.0;
        let expected_red = (255.0_f32 * alpha + 10.0_f32 * (1.0 - alpha)).round() as u8;
        let expected_green = (20.0_f32 * (1.0 - alpha)).round() as u8;
        let expected_blue = (30.0_f32 * (1.0 - alpha)).round() as u8;
        assert_eq!(pixel[..3], [expected_red, expected_green, expected_blue]);
    }

    #[test]
    fn rounded_swatch_edges_are_antialiased() {
        let mut out = rendered(60, 60, [255, 255, 255, 255], 2.0);
        paint(&mut out, [0, 0, 0, 255], 30.0);
        let data = out.pixmap.data();
        let width = 60usize;
        // 左上角（18,14）到圆心（32,28）的弧上总会有覆盖一半左右的像素：既不是纯白也不是纯黑。
        let partial = (14..32).any(|y| {
            (18..32).any(|x| {
                let offset = (y * width + x) * 4;
                let value = data[offset];
                value > 8 && value < 247
            })
        });
        assert!(partial, "圆角边缘应当有抗锯齿的过渡像素");
    }
}
