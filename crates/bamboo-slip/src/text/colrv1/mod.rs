//! COLRv1 彩色矢量字形栅格化：基于 `skrifa` 遍历绘制图并落到 `tiny-skia` 预乘 RGBA 位图。
//! 主要覆盖 Android 13+ 的 `NotoColorEmoji.ttf`（仅含 `glyf + COLR v1`，`swash` 不支持）。

mod painter;
mod pen;

use std::sync::Arc;

use skrifa::color::ColorGlyphFormat;
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{Color as SkiaColor, Pixmap, Transform};

use self::painter::SkiaColrPainter;
use crate::color::Color;

/// 栅格化后的彩色字形位图（预乘 RGBA `Pixmap`，`Arc` 共享避免缓存命中时拷贝像素），偏移语义与 `swash::Placement` 一致。
#[derive(Clone)]
pub(super) struct ColrBitmap {
    pub left: i32,

    pub top: i32,

    pub pixmap: Arc<Pixmap>,
}

/// 解析字体第 0 套 CPAL 调色板（按字体缓存，避免每个字形重解析上千条颜色）。
pub(super) fn parse_palette(font_data: &[u8], face_index: u32) -> Vec<SkiaColor> {
    let Ok(font) = FontRef::from_index(font_data, face_index) else {
        return Vec::new();
    };
    font.color_palettes()
        .get(0)
        .map(|p| {
            p.colors()
                .iter()
                .map(|c| SkiaColor::from_rgba8(c.red, c.green, c.blue, c.alpha))
                .collect()
        })
        .unwrap_or_default()
}

/// 尝试按 COLRv1（无则退回 COLRv0）把 `glyph_id` 栅格成预乘 RGBA 位图；不是彩色字形返回 `None`。
pub(super) fn rasterize(
    font_data: &[u8],
    face_index: u32,
    glyph_id: u16,
    size_px: f32,
    foreground: Color,
    palette: &[SkiaColor],
) -> Option<ColrBitmap> {
    if size_px <= 0.0 || !size_px.is_finite() {
        return None;
    }
    let font = FontRef::from_index(font_data, face_index).ok()?;
    let gid = GlyphId::from(glyph_id);
    let color_glyph = font
        .color_glyphs()
        .get_with_format(gid, ColorGlyphFormat::ColrV1)
        .or_else(|| {
            font.color_glyphs()
                .get_with_format(gid, ColorGlyphFormat::ColrV0)
        })?;

    let upem = font.head().ok()?.units_per_em() as f32;
    if upem <= 0.0 {
        return None;
    }
    let scale = size_px / upem;
    let location = LocationRef::default();

    // 优先用 COLRv1 clip box；没有时退回字体度量框
    let (min_x, min_y, max_x, max_y) =
        if let Some(bb) = color_glyph.bounding_box(location, Size::new(size_px)) {
            (bb.x_min, bb.y_min, bb.x_max, bb.y_max)
        } else {
            let metrics = font.metrics(Size::new(size_px), location);
            let adv = font
                .glyph_metrics(Size::new(size_px), location)
                .advance_width(gid)
                .unwrap_or(size_px);
            let asc = metrics.ascent.max(size_px * 0.85);
            let desc = metrics.descent.min(-size_px * 0.2);
            (0.0, desc, adv.max(size_px), asc)
        };

    let pad = 2.0f32;
    let left = (min_x - pad).floor() as i32;
    let right = (max_x + pad).ceil() as i32;
    let top = (max_y + pad).ceil() as i32;
    let bottom = (min_y - pad).floor() as i32;
    let width = (right - left).clamp(1, 512) as u32;
    let height = (top - bottom).clamp(1, 512) as u32;

    // 字体坐标 (fx, fy, y 向上) → 位图坐标 (px, py, y 向下)
    let root_transform = Transform::from_row(scale, 0.0, 0.0, -scale, -(left as f32), top as f32);

    let fg = SkiaColor::from_rgba8(foreground.r, foreground.g, foreground.b, foreground.a);
    let root_pixmap = Pixmap::new(width, height)?;

    let mut painter = SkiaColrPainter::new(&font, palette, fg, root_pixmap, root_transform);
    if color_glyph.paint(location, &mut painter).is_err() {
        return None;
    }

    let pixmap = painter.into_pixmap()?;
    let has_ink = pixmap.data().as_chunks::<4>().0.iter().any(|px| px[3] > 0);
    if !has_ink {
        return None;
    }

    Some(ColrBitmap {
        left,
        top,
        pixmap: Arc::new(pixmap),
    })
}
