//! 滑行输入的轨迹。

use crate::surface::SurfaceFrame;
use bamboo_slip::tiny_skia::PathBuilder;
use bamboo_slip::{Canvas, Color, DirtyRect};

pub(in crate::surface) fn draw_swipe_trail(canvas: &mut Canvas, frame: &SurfaceFrame<'_>) {
    if frame.swipe_trail.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(frame.swipe_trail[0].x, frame.swipe_trail[0].y);
    for point in &frame.swipe_trail[1..] {
        pb.line_to(point.x, point.y);
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let brand = frame.palette.brand;
    let trail_color = Color::rgba(brand.r, brand.g, brand.b, 0xB0);
    canvas.stroke_path_round(&path, 5.0 * frame.layout.scale, trail_color);
}

pub(in crate::surface) fn swipe_trail_dirty_rect(frame: &SurfaceFrame<'_>) -> DirtyRect {
    if frame.swipe_trail.len() < 2 {
        return DirtyRect::empty();
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for pt in frame.swipe_trail {
        min_x = min_x.min(pt.x);
        min_y = min_y.min(pt.y);
        max_x = max_x.max(pt.x);
        max_y = max_y.max(pt.y);
    }
    let pad = (6.0 * frame.layout.scale).ceil();
    DirtyRect::from_bounds(
        min_x - pad,
        min_y - pad,
        max_x + pad,
        max_y + pad,
        frame.layout.width_px,
        frame.layout.height_px,
    )
}
