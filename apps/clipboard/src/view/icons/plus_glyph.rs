//! [`PlusGlyph`]：新增常用语按钮的加号图标。

use bamboo_slip::tiny_skia::PathBuilder;
use bamboo_slip::{Canvas, Color, Icon};

#[derive(Debug)]
pub(in crate::view) struct PlusGlyph;

impl Icon for PlusGlyph {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let mid_x = x + size * 0.5;
        let mid_y = y + size * 0.5;
        let pad = size * 0.18;
        let mut path = PathBuilder::new();
        path.move_to(mid_x, y + pad);
        path.line_to(mid_x, y + size - pad);
        path.move_to(x + pad, mid_y);
        path.line_to(x + size - pad, mid_y);
        if let Some(path) = path.finish() {
            canvas.stroke_outline(&path, size * 0.10, color);
        }
    }
}
