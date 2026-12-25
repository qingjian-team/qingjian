//! 候选展开网格底部的分批栏「上一批 · 页码 · 下一批」：几何、绘制与命中，跟在最后一行候选下面一起滚动。

use bamboo_slip::{Canvas, FontWeight, TextPainter};

use crate::panel::chrome::text_style;
use crate::panel::hit::PanelHit;
use crate::panel::rect::PanelRect;
use crate::session::CandidateBatch;
use crate::theme::MobilePalette;

/// 分批栏高度（点）。
const PAGER_ROW_PT: f32 = 46.0;

/// 「上一批」「下一批」字号（点）。
const BUTTON_PT: f32 = 14.0;

/// 页码字号（点）。
const LABEL_PT: f32 = 13.0;

/// 分批栏占的高度（像素）；不分批时为 0。
pub(in crate::panel) fn pager_height(batch: Option<CandidateBatch>, scale: f32) -> f32 {
    if batch.is_some() {
        PAGER_ROW_PT * scale
    } else {
        0.0
    }
}

/// 三格（上一批、页码、下一批）的位置，`top` 是最后一行候选的底边，坐标系随 `top`。
fn pager_rects(width: f32, top: f32, scale: f32) -> [PanelRect; 3] {
    let w = width / 3.0;
    [0.0, 1.0, 2.0].map(|column| PanelRect {
        x: w * column,
        y: top,
        w,
        h: PAGER_ROW_PT * scale,
    })
}

/// 能点的按钮：文案、命中、位置；到头的那一侧不给。
pub(in crate::panel) fn pager_buttons(
    batch: CandidateBatch,
    width: f32,
    top: f32,
    scale: f32,
) -> Vec<(&'static str, PanelHit, PanelRect)> {
    let [previous, _, next] = pager_rects(width, top, scale);
    let mut buttons = Vec::with_capacity(2);
    if batch.has_previous() {
        buttons.push(("上一批", PanelHit::PreviousCandidateBatch, previous));
    }
    if batch.has_next() {
        buttons.push(("下一批", PanelHit::NextCandidateBatch, next));
    }
    buttons
}

/// 画分批栏，`(x, top)` 是它在画布上的左上角；到头的那一侧用淡色。
#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn draw_pager(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    batch: CandidateBatch,
    x: f32,
    top: f32,
    width: f32,
    scale: f32,
    text_scale: f32,
) {
    let [previous, label, next] = pager_rects(width, top, scale);
    let button_color = |enabled| {
        if enabled {
            palette.brand
        } else {
            palette.gloss
        }
    };
    let page = batch.label();
    for (text, rect, size, color) in [
        (
            "上一批",
            previous,
            BUTTON_PT,
            button_color(batch.has_previous()),
        ),
        (page.as_str(), label, LABEL_PT, palette.gloss),
        ("下一批", next, BUTTON_PT, button_color(batch.has_next())),
    ] {
        let style = text_style(
            size * text_scale,
            scale,
            FontWeight::REGULAR,
            color,
            palette.text_gamma,
        );
        let measured = painter.measure(text, &style);
        painter.draw(
            canvas,
            text,
            &style,
            x + rect.x + (rect.w - measured.width) * 0.5,
            rect.y + (rect.h - measured.height) * 0.5,
        );
    }
}
