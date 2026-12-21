//! 键盘高度调节手柄。

use crate::layout::KeyboardLayout;
use crate::panel::chrome::text_style;
use crate::panel::resize_done_rect;
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

/// 在候选条区域绘制键盘高度调节手柄（居中把手条 + 提示语 + 右侧品牌色胶囊「完成」）。
pub fn draw_resize_handle(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    _height_percent: u16,
) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let top = layout.strip_top_px();
    let h = layout.strip_height_px;
    let cx = w * 0.5;

    canvas.fill_rect(0.0, top, w, h, palette.board);

    // 顶上居中短把手条（44dp × 5dp，圆角 3dp）
    canvas.fill_round_rect(
        cx - 22.0 * scale,
        top + 10.0 * scale,
        44.0 * scale,
        5.0 * scale,
        3.0 * scale,
        palette.faint,
    );

    // 居中提示文字（11.5sp，palette.gloss）
    let hint = "上下拖动调整键盘高度";
    let hint_style = text_style(
        11.5,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let hsz = painter.measure(hint, &hint_style);
    painter.draw(
        canvas,
        hint,
        &hint_style,
        cx - hsz.width * 0.5,
        top + h * 0.5 + 12.0 * scale - hsz.height * 0.78,
    );

    // 右侧品牌色胶囊「完成」（radius 15dp）
    let (dx, dy, dw, dh) = resize_done_rect(layout);
    canvas.fill_round_rect(dx, dy, dw, dh, 15.0 * scale, palette.brand);
    let done_style = text_style(
        14.0,
        scale,
        FontWeight::REGULAR,
        palette.on_brand,
        palette.text_gamma,
    );
    let dsz = painter.measure("完成", &done_style);
    painter.draw(
        canvas,
        "完成",
        &done_style,
        dx + (dw - dsz.width) * 0.5,
        dy + (dh - dsz.height) * 0.5,
    );
}
