//! 剪贴板全屏图片预览覆盖层：居中显示降采样大图，底部「返回 / 保存相册 / 发送(或复制图片)」三按钮。

use bamboo_slip::tiny_skia::Transform;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

use crate::layout::KeyboardLayout;
use crate::overlays::image_cache::{ImageCache, MAX_PREVIEW_PIXEL_SIZE};
use crate::panel::chrome::text_style;
use crate::theme::MobilePalette;

const BAR_HEIGHT_PT: f32 = 48.0;
const PAD_PT: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewButton {
    Back,
    Save,
    Primary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePreviewState {
    pub path: String,

    /// 正在操作预览的手指 id，其他手指一律不响应。
    pub pointer: Option<u64>,

    /// 这根手指当前所在的按钮。
    pub pressed: Option<PreviewButton>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePreviewSnapshot {
    pub path: String,
    pub pressed: Option<PreviewButton>,
}

impl ImagePreviewState {
    pub fn new(path: String) -> Self {
        Self {
            path,
            pointer: None,
            pressed: None,
        }
    }

    pub fn snapshot(&self) -> ImagePreviewSnapshot {
        ImagePreviewSnapshot {
            path: self.path.clone(),
            pressed: self.pressed,
        }
    }
}

/// 预览主按钮文案（iOS 系统限制无法直接发送图片，文案为「复制图片」；Android 为「发送」）。
pub fn primary_button_label() -> &'static str {
    #[cfg(target_os = "ios")]
    {
        "复制图片"
    }
    #[cfg(not(target_os = "ios"))]
    {
        "发送"
    }
}

/// 命中测试：落入底部操作栏返回对应按钮，其余区域返回 `None`（点击空白/大图关闭预览）。
pub fn hit_test_image_preview(layout: &KeyboardLayout, x: f32, y: f32) -> Option<PreviewButton> {
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let bar_h = BAR_HEIGHT_PT * layout.scale;
    let bar_top = (h - bar_h).max(0.0);
    if y < bar_top || y > h || x < 0.0 || x > w {
        return None;
    }
    let col = ((x / (w / 3.0).max(1.0)).floor() as i32).clamp(0, 2);
    Some(match col {
        0 => PreviewButton::Back,
        1 => PreviewButton::Save,
        _ => PreviewButton::Primary,
    })
}

/// 按钮文案。
pub(crate) fn preview_button_title(button: PreviewButton) -> &'static str {
    match button {
        PreviewButton::Back => "返回",
        PreviewButton::Save => "保存相册",
        PreviewButton::Primary => primary_button_label(),
    }
}

/// 底部三个按钮的 `(x, y, 宽, 高)`。
pub(crate) fn preview_button_rects(
    layout: &KeyboardLayout,
) -> [(PreviewButton, (f32, f32, f32, f32)); 3] {
    let w = layout.width_px as f32 / 3.0;
    let h = BAR_HEIGHT_PT * layout.scale;
    let y = (layout.height_px as f32 - h).max(0.0);
    [
        (PreviewButton::Back, (0.0, y, w, h)),
        (PreviewButton::Save, (w, y, w, h)),
        (PreviewButton::Primary, (w * 2.0, y, w, h)),
    ]
}

/// 在画布上绘制全屏剪贴板图片预览层。
pub fn draw_image_preview(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    image_cache: &mut ImageCache,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    state: &ImagePreviewState,
) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let top = layout.top_bar_height_px;
    let area_h = (h - top).max(1.0);
    let bar_h = (BAR_HEIGHT_PT * scale).min(area_h * 0.4);
    let bar_top = h - bar_h;
    let pad = PAD_PT * scale;

    canvas.fill_rect(0.0, top, w, area_h, palette.board);

    let img_box_x = pad;
    let img_box_y = top + pad;
    let img_box_w = (w - pad * 2.0).max(1.0);
    let img_box_h = (bar_top - top - pad * 2.0).max(1.0);
    let max_px = (img_box_w.max(img_box_h).ceil() as u32).clamp(128, MAX_PREVIEW_PIXEL_SIZE);

    if let Some(pixmap) = image_cache.get_preview(&state.path, max_px) {
        let pw = pixmap.width() as f32;
        let ph = pixmap.height() as f32;
        let fit = (img_box_w / pw).min(img_box_h / ph);
        let draw_w = (pw * fit).max(1.0);
        let draw_h = (ph * fit).max(1.0);
        let draw_x = img_box_x + (img_box_w - draw_w) * 0.5;
        let draw_y = img_box_y + (img_box_h - draw_h) * 0.5;
        let radius = 8.0 * scale;
        canvas.push_clip(draw_x, draw_y, draw_w, draw_h, radius);
        let transform =
            Transform::from_scale(draw_w / pw, draw_h / ph).post_translate(draw_x, draw_y);
        canvas.draw_transformed(pixmap, transform, 1.0);
        canvas.pop_clip();
    } else {
        let fallback = "图片无法预览";
        let style = text_style(
            14.0,
            scale,
            FontWeight::REGULAR,
            palette.gloss,
            palette.text_gamma,
        );
        let sz = painter.measure(fallback, &style);
        painter.draw(
            canvas,
            fallback,
            &style,
            img_box_x + (img_box_w - sz.width) * 0.5,
            img_box_y + (img_box_h - sz.height) * 0.5,
        );
    }

    // 底部三按钮操作栏
    canvas.fill_rect(0.0, bar_top, w, bar_h, palette.strip_bg);
    let div_h = (0.7 * scale).max(1.0);
    canvas.fill_rect(0.0, bar_top, w, div_h, palette.faint);

    let buttons = [
        (PreviewButton::Back, palette.text, FontWeight::REGULAR),
        (PreviewButton::Save, palette.text, FontWeight::REGULAR),
        (PreviewButton::Primary, palette.brand, FontWeight(600)),
    ];
    let btn_w = w / 3.0;
    for (i, (kind, color, weight)) in buttons.into_iter().enumerate() {
        let label = preview_button_title(kind);
        let bx = i as f32 * btn_w;
        if state.pressed == Some(kind) {
            canvas.fill_rect(bx, bar_top + div_h, btn_w, bar_h - div_h, palette.pressed);
        }
        let style = text_style(15.0, scale, weight, color, palette.text_gamma);
        let sz = painter.measure(label, &style);
        painter.draw(
            canvas,
            label,
            &style,
            bx + (btn_w - sz.width) * 0.5,
            bar_top + (bar_h - sz.height) * 0.5,
        );
    }
}
