//! 状态条的齿轮：八齿的实心齿环，中间挖一个圆孔；要在 15 点左右的小尺寸下认得出，所以不用细描边。
//! 自己画是为了不受字体回退影响：Segoe UI Emoji 会把 U+2699 画成彩色。

use std::f32::consts::TAU;

use bamboo_slip::tiny_skia::{BlendMode, PathBuilder, Pixmap};

use bamboo_slip::{Canvas, Color, Icon};

/// 齿数。
const TEETH: usize = 8;

/// 齿顶、齿根、中孔的半径相对边长的比例。
const TIP_RATIO: f32 = 0.48;
const ROOT_RATIO: f32 = 0.36;
const HOLE_RATIO: f32 = 0.16;

#[derive(Debug)]
pub(super) struct Gear;

impl Icon for Gear {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        draw_gear(canvas, x, y, size, color);
    }
}

fn draw_gear(canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
    let side = size.ceil() as u32 + 1;
    let Some(icon) = Pixmap::new(side, side) else {
        return;
    };
    let mut layer = Canvas::from_pixmap(icon);
    if let Some(outer) = gear_outline(size) {
        layer.fill_path(&outer, color, BlendMode::SourceOver);
    }
    let center = size / 2.0;
    let mut hole = PathBuilder::new();
    hole.push_circle(center, center, size * HOLE_RATIO);
    if let Some(hole) = hole.finish() {
        layer.fill_path(&hole, Color::rgb(0, 0, 0), BlendMode::Clear);
    }
    let icon = layer.into_pixmap();
    canvas.blend_pixmap(x.round() as i32, y.round() as i32, &icon);
}

/// 齿轮外轮廓：齿顶与齿根交替的折线。
fn gear_outline(size: f32) -> Option<bamboo_slip::tiny_skia::Path> {
    let center = size / 2.0;
    let outer = size * TIP_RATIO;
    let inner = size * ROOT_RATIO;
    // 每齿四个顶点：齿根起、齿顶起、齿顶止、齿根止；齿顶略窄于齿根
    let step = TAU / TEETH as f32;
    let root_half = step * 0.3;
    let tip_half = step * 0.2;
    let mut path = PathBuilder::new();
    for i in 0..TEETH {
        let mid = i as f32 * step;
        let points = [
            (mid - root_half, inner),
            (mid - tip_half, outer),
            (mid + tip_half, outer),
            (mid + root_half, inner),
        ];
        for (j, (angle, radius)) in points.iter().enumerate() {
            let px = center + radius * angle.cos();
            let py = center + radius * angle.sin();
            if i == 0 && j == 0 {
                path.move_to(px, py);
            } else {
                path.line_to(px, py);
            }
        }
    }
    path.close();
    path.finish()
}
