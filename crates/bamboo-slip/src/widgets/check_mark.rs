//! 勾选框里的对勾与半选短横。

use tiny_skia::PathBuilder;

use crate::canvas::Canvas;
use crate::color::Color;
use crate::scene::Icon;

#[derive(Debug)]
pub(super) struct CheckMark;

impl Icon for CheckMark {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let mut path = PathBuilder::new();
        path.move_to(x + size * 0.26, y + size * 0.52);
        path.line_to(x + size * 0.43, y + size * 0.69);
        path.line_to(x + size * 0.75, y + size * 0.33);
        if let Some(path) = path.finish() {
            canvas.stroke_outline(&path, size * 0.13, color);
        }
    }
}

/// 勾选框半选状态（部分选中 / 部分启用）的水平短横。
#[derive(Debug)]
pub(super) struct DashMark;

impl Icon for DashMark {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let mut path = PathBuilder::new();
        path.move_to(x + size * 0.25, y + size * 0.5);
        path.line_to(x + size * 0.75, y + size * 0.5);
        if let Some(path) = path.finish() {
            canvas.stroke_outline(&path, size * 0.13, color);
        }
    }
}
