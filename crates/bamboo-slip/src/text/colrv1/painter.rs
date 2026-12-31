//! `skrifa::color::ColorPainter` 的 `tiny-skia` 实现：承接 COLRv1 绘制图的变换、裁剪、渐变填充与图层混合。

use skrifa::color::{
    Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform as ColrTransform,
};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;
use skrifa::raw::types::BoundingBox;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{
    BlendMode, Color as SkiaColor, FillRule, FilterQuality, GradientStop, LinearGradient, Mask,
    Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode,
    SweepGradient, Transform,
};

use super::pen::PathPen;

pub(super) struct SkiaColrPainter<'a> {
    font: &'a FontRef<'a>,

    palette: &'a [SkiaColor],

    foreground: SkiaColor,

    width: u32,

    height: u32,

    layers: Vec<(Pixmap, BlendMode)>,

    transforms: Vec<Transform>,

    clips: Vec<Option<Mask>>,
}

impl<'a> SkiaColrPainter<'a> {
    pub(super) fn new(
        font: &'a FontRef<'a>,
        palette: &'a [SkiaColor],
        foreground: SkiaColor,
        root_pixmap: Pixmap,
        root_transform: Transform,
    ) -> Self {
        let (width, height) = (root_pixmap.width(), root_pixmap.height());
        Self {
            font,
            palette,
            foreground,
            width,
            height,
            layers: vec![(root_pixmap, BlendMode::SourceOver)],
            transforms: vec![root_transform],
            clips: Vec::new(),
        }
    }

    pub(super) fn into_pixmap(self) -> Option<Pixmap> {
        self.layers.into_iter().next().map(|(pixmap, _)| pixmap)
    }

    fn current_transform(&self) -> Transform {
        self.transforms.last().copied().unwrap_or_default()
    }

    fn current_clip(&self) -> Option<&Mask> {
        self.clips.last().and_then(Option::as_ref)
    }

    fn current_pixmap_mut(&mut self) -> &mut Pixmap {
        &mut self.layers.last_mut().expect("root layer always exists").0
    }

    fn resolve_color(&self, palette_index: u16, alpha: f32) -> SkiaColor {
        let base = if palette_index == 0xFFFF {
            self.foreground
        } else {
            self.palette
                .get(usize::from(palette_index))
                .copied()
                .unwrap_or(self.foreground)
        };
        let a = (base.alpha() * alpha).clamp(0.0, 1.0);
        SkiaColor::from_rgba(base.red(), base.green(), base.blue(), a).unwrap_or(base)
    }

    fn glyph_path(&self, glyph_id: GlyphId) -> Option<Path> {
        let outline = self.font.outline_glyphs().get(glyph_id)?;
        let mut pen = PathPen::new();
        outline
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                &mut pen,
            )
            .ok()?;
        pen.finish()
    }

    fn make_stops(&self, stops: &[ColorStop]) -> Vec<(f32, SkiaColor)> {
        let mut out: Vec<(f32, SkiaColor)> = stops
            .iter()
            .map(|s| {
                (
                    s.offset.clamp(0.0, 1.0),
                    self.resolve_color(s.palette_index, s.alpha),
                )
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    fn build_shader(
        &self,
        brush: Brush<'_>,
        shader_transform: Transform,
    ) -> Option<Shader<'static>> {
        match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => Some(Shader::SolidColor(self.resolve_color(palette_index, alpha))),
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => {
                let stops = to_gradient_stops(&self.make_stops(color_stops));
                LinearGradient::new(
                    Point::from_xy(p0.x, p0.y),
                    Point::from_xy(p1.x, p1.y),
                    stops,
                    to_spread(extend),
                    shader_transform,
                )
            }
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => {
                let mut stops = self.make_stops(color_stops);
                if stops.is_empty() {
                    return None;
                }
                if stops.len() == 1 {
                    return Some(Shader::SolidColor(stops[0].1));
                }
                // COLRv1 归一化允许负半径；tiny-skia 要求 r0、r1 >= 0
                let (p0, rad0, p1, rad1) = clamp_negative_radii(
                    Point::from_xy(c0.x, c0.y),
                    r0,
                    Point::from_xy(c1.x, c1.y),
                    r1,
                    &mut stops,
                )?;
                RadialGradient::new(
                    p0,
                    rad0,
                    p1,
                    rad1,
                    to_gradient_stops(&stops),
                    to_spread(extend),
                    shader_transform,
                )
            }
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => {
                let stops = self.make_stops(color_stops);
                if stops.is_empty() {
                    return None;
                }
                if stops.len() == 1 {
                    return Some(Shader::SolidColor(stops[0].1));
                }
                let (sa, ea) = if start_angle <= end_angle {
                    (start_angle, end_angle)
                } else {
                    (end_angle, start_angle)
                };
                SweepGradient::new(
                    Point::from_xy(c0.x, c0.y),
                    sa,
                    ea,
                    to_gradient_stops(&stops),
                    to_spread(extend),
                    shader_transform,
                )
            }
        }
    }

    fn push_clip_path(&mut self, path: Option<Path>) {
        let Some(path) = path else {
            self.clips.push(self.current_clip().cloned());
            return;
        };
        let Some(mut mask) = Mask::new(self.width, self.height) else {
            self.clips.push(self.current_clip().cloned());
            return;
        };
        mask.fill_path(&path, FillRule::Winding, true, self.current_transform());
        if let Some(prev) = self.current_clip() {
            for (dst, &src) in mask.data_mut().iter_mut().zip(prev.data()) {
                *dst = ((*dst as u16 * src as u16 + 127) / 255) as u8;
            }
        }
        self.clips.push(Some(mask));
    }
}

impl ColorPainter for SkiaColrPainter<'_> {
    fn push_transform(&mut self, transform: ColrTransform) {
        let next = self
            .current_transform()
            .pre_concat(to_skia_transform(transform));
        self.transforms.push(next);
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        let path = self.glyph_path(glyph_id);
        self.push_clip_path(path);
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let path = Rect::from_ltrb(
            clip_box.x_min,
            clip_box.y_min,
            clip_box.x_max,
            clip_box.y_max,
        )
        .map(PathBuilder::from_rect);
        self.push_clip_path(path);
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let transform = self.current_transform();
        let Some(shader) = self.build_shader(brush, transform) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        let Some(rect) = Rect::from_xywh(0.0, 0.0, self.width as f32, self.height as f32) else {
            return;
        };
        let clip = self.clips.last().and_then(Option::as_ref);
        let pixmap = &mut self.layers.last_mut().expect("root layer").0;
        pixmap.fill_rect(rect, &paint, Transform::identity(), clip);
    }

    fn fill_glyph(
        &mut self,
        glyph_id: GlyphId,
        brush_transform: Option<ColrTransform>,
        brush: Brush<'_>,
    ) {
        let Some(path) = self.glyph_path(glyph_id) else {
            return;
        };
        let cur = self.current_transform();
        // `fill_path` 会把 `cur` 同时用到路径和渐变上，这里只给画笔自己的变换
        let brush_transform = brush_transform.map(to_skia_transform).unwrap_or_default();
        let Some(shader) = self.build_shader(brush, brush_transform) else {
            return;
        };
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        let clip = self.clips.last().and_then(Option::as_ref);
        let pixmap = &mut self.layers.last_mut().expect("root layer").0;
        pixmap.fill_path(&path, &paint, FillRule::Winding, cur, clip);
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        let Some(layer) = Pixmap::new(self.width, self.height) else {
            return;
        };
        self.layers.push((layer, to_blend_mode(composite_mode)));
    }

    fn pop_layer(&mut self) {
        if self.layers.len() <= 1 {
            return;
        }
        let Some((top, blend_mode)) = self.layers.pop() else {
            return;
        };
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode,
            quality: FilterQuality::Nearest,
        };
        self.current_pixmap_mut().draw_pixmap(
            0,
            0,
            top.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }
}

fn to_skia_transform(t: ColrTransform) -> Transform {
    Transform::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy)
}

fn to_spread(extend: Extend) -> SpreadMode {
    match extend {
        Extend::Pad => SpreadMode::Pad,
        Extend::Repeat => SpreadMode::Repeat,
        Extend::Reflect => SpreadMode::Reflect,
        _ => SpreadMode::Pad,
    }
}

fn to_blend_mode(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::SrcOver => BlendMode::SourceOver,
        CompositeMode::DestOver => BlendMode::DestinationOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestinationIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestinationOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestinationAtop,
        CompositeMode::Xor => BlendMode::Xor,
        CompositeMode::Plus => BlendMode::Plus,
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        _ => BlendMode::SourceOver,
    }
}

fn to_gradient_stops(stops: &[(f32, SkiaColor)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|&(pos, color)| GradientStop::new(pos, color))
        .collect()
}

/// 处理 COLRv1 规范中归一化后可能出现的负半径（沿两圆连线截断到 r = 0 处）。
fn clamp_negative_radii(
    p0: Point,
    r0: f32,
    p1: Point,
    r1: f32,
    stops: &mut [(f32, SkiaColor)],
) -> Option<(Point, f32, Point, f32)> {
    if r0 >= 0.0 && r1 >= 0.0 {
        return Some((p0, r0, p1, r1));
    }
    if r0 < 0.0 && r1 < 0.0 {
        return None;
    }
    let dr = r1 - r0;
    if dr.abs() < 1e-6 {
        return None;
    }
    let t = (-r0 / dr).clamp(0.0, 1.0);
    let zero_pt = Point::from_xy(p0.x + (p1.x - p0.x) * t, p0.y + (p1.y - p0.y) * t);
    if r0 < 0.0 {
        let denom = (1.0 - t).max(1e-6);
        for (pos, _) in stops.iter_mut() {
            *pos = ((*pos - t) / denom).clamp(0.0, 1.0);
        }
        Some((zero_pt, 0.0, p1, r1.max(0.0)))
    } else {
        let denom = t.max(1e-6);
        for (pos, _) in stops.iter_mut() {
            *pos = (*pos / denom).clamp(0.0, 1.0);
        }
        Some((p0, r0.max(0.0), zero_pt, 0.0))
    }
}

#[cfg(test)]
mod tests {
    use cosmic_text::fontdb::Database;

    use super::*;

    type Rgb = (u8, u8, u8);

    /// 渐变跟字形用同一套坐标：缩放只算一次，竖直渐变从字底的红过渡到字顶的蓝，而不是整个字只剩一头的颜色。
    #[test]
    fn a_gradient_spans_the_glyph_it_fills() {
        let mut db = Database::new();
        db.load_system_fonts();
        let checked = db.faces().any(|face| {
            db.with_face_data(face.id, gradient_ends)
                .flatten()
                .map(|(bottom, top)| {
                    assert!(bottom.0 > 160 && bottom.2 < 96, "字底不是红的：{bottom:?}");
                    assert!(top.2 > 160 && top.0 < 96, "字顶不是蓝的：{top:?}");
                })
                .is_some()
        });
        if !checked {
            eprintln!("没有带轮廓的系统字体，跳过");
        }
    }

    /// 用红到蓝的渐变填 `I`，返回最低与最高一行实心像素的颜色；字体画不出 `I` 为 `None`。
    fn gradient_ends(data: &[u8], index: u32) -> Option<(Rgb, Rgb)> {
        const SIZE: f32 = 100.0;
        let font = FontRef::from_index(data, index).ok()?;
        let glyph = font.charmap().map('I')?;
        let upem = f32::from(
            font.metrics(Size::unscaled(), LocationRef::default())
                .units_per_em,
        );
        let scale = SIZE / upem;
        let palette = [
            SkiaColor::from_rgba8(255, 0, 0, 255),
            SkiaColor::from_rgba8(0, 0, 255, 255),
        ];
        let mut painter = SkiaColrPainter::new(
            &font,
            &palette,
            SkiaColor::BLACK,
            Pixmap::new(200, 200)?,
            Transform::from_row(scale, 0.0, 0.0, -scale, 50.0, 150.0),
        );
        let bounds = painter.glyph_path(glyph)?.bounds();
        if bounds.height() < upem * 0.4 {
            return None;
        }
        let stop = |offset, palette_index| ColorStop {
            offset,
            palette_index,
            alpha: 1.0,
        };
        painter.fill_glyph(
            glyph,
            None,
            Brush::LinearGradient {
                p0: skrifa::raw::types::Point::new(0.0, bounds.top()),
                p1: skrifa::raw::types::Point::new(0.0, bounds.bottom()),
                color_stops: &[stop(0.0, 0), stop(1.0, 1)],
                extend: Extend::Pad,
            },
        );
        let pixmap = painter.into_pixmap()?;
        let mut solid = pixmap
            .pixels()
            .iter()
            .filter(|pixel| pixel.alpha() == 255)
            .map(|pixel| (pixel.red(), pixel.green(), pixel.blue()));
        let top = solid.next()?;
        Some((solid.next_back()?, top))
    }
}
