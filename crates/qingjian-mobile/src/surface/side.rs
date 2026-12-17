//! 九宫格 / 数字键盘左侧栏。

use crate::surface::SurfaceFrame;
use crate::surface::key::text_style;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

pub(in crate::surface) fn draw_side_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    frame: &SurfaceFrame<'_>,
) {
    let Some((sx, sy, sw, sh)) = frame.layout.side_bounds else {
        return;
    };
    let scale = frame.layout.scale;
    let radius = frame.palette.key_radius_pt * scale;
    // 一块 functionalKey 圆角面板，无底影、无内部横分隔线，clipRect 裁切滚动内容
    canvas.fill_round_rect(sx, sy, sw, sh, radius, frame.palette.function_key);

    canvas.push_clip(sx, sy, sw, sh, radius);
    let kts = frame.key_text_scale.clamp(0.75, 1.5);
    let style = text_style(
        17.0 * kts,
        scale,
        FontWeight::REGULAR,
        frame.palette.text,
        frame.palette.text_gamma,
    );
    for slot in frame.side_slots {
        if slot.y + slot.height < sy || slot.y > sy + sh {
            continue;
        }
        let measured = painter.measure(&slot.label, &style);
        let tx = slot.x + (slot.width - measured.width) * 0.5;
        let ty = slot.y + (slot.height - measured.height) * 0.5;
        painter.draw(canvas, &slot.label, &style, tx, ty);
    }
    canvas.pop_clip();
}
