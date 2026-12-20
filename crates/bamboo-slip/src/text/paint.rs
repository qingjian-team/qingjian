//! 文字绘制：普通、彩色、描边与按宽度截断后的绘制。

#[cfg(not(target_os = "ios"))]
use std::collections::HashMap;
use std::ops::Range;

#[cfg(not(target_os = "ios"))]
use cosmic_text::{FontSystem, SwashCache, SwashContent};

use crate::canvas::Canvas;
#[cfg(not(target_os = "ios"))]
use crate::canvas::premultiply_table_gamma;
use crate::color::Color;
use crate::text::style::TextStyle;

#[cfg(not(target_os = "ios"))]
use crate::text::shaped::ShapedRun;

#[cfg(not(target_os = "ios"))]
use crate::text::SWASH_CACHE_LIMIT;
use crate::text::TextPainter;
#[cfg(not(target_os = "ios"))]
use crate::text::colr_bitmap;
#[cfg(not(target_os = "ios"))]
use crate::text::draw_decoration;
#[cfg(not(target_os = "ios"))]
use crate::text::is_colr_font;
#[cfg(not(target_os = "ios"))]
use crate::text::tracking_px;

/// 算字形的物理整数位置与亚像素档位：把负坐标先平移整数像素到非负区再算，
/// 避免 `cosmic-text` 内部按 `trunc / fract` 对负坐标产生 1 像素偏移（脏矩形局部重画与滚动裁剪时都需与整张画逐像素一致）。
#[cfg(not(target_os = "ios"))]
#[inline]
pub(in crate::text) fn physical_glyph(
    glyph: &cosmic_text::LayoutGlyph,
    x: f32,
    y: f32,
) -> cosmic_text::PhysicalGlyph {
    let shift_x = if x < 0.0 { (-x).ceil() as i32 } else { 0 };
    let shift_y = if y < 0.0 { (-y).ceil() as i32 } else { 0 };
    let mut physical = glyph.physical((x + shift_x as f32, y + shift_y as f32), 1.0);
    physical.x -= shift_x;
    physical.y -= shift_y;
    physical
}

#[cfg(not(target_os = "ios"))]
pub(in crate::text) fn append_outline(
    cache: &mut SwashCache,
    font_system: &mut FontSystem,
    cache_key: cosmic_text::CacheKey,
    origin_x: f32,
    origin_y: f32,
    path: &mut tiny_skia::PathBuilder,
) {
    let Some(commands) = cache.get_outline_commands(font_system, cache_key) else {
        return;
    };
    for command in commands {
        let at = |p: zeno::Point| (origin_x + p.x, origin_y - p.y);
        match *command {
            zeno::Command::MoveTo(p) => {
                let (px, py) = at(p);
                path.move_to(px, py);
            }
            zeno::Command::LineTo(p) => {
                let (px, py) = at(p);
                path.line_to(px, py);
            }
            zeno::Command::QuadTo(c, p) => {
                let ((cx, cy), (px, py)) = (at(c), at(p));
                path.quad_to(cx, cy, px, py);
            }
            zeno::Command::CurveTo(c1, c2, p) => {
                let ((ax, ay), (bx, by), (px, py)) = (at(c1), at(c2), at(p));
                path.cubic_to(ax, ay, bx, by, px, py);
            }
            zeno::Command::Close => path.close(),
        }
    }
}

/// 覆盖率 → gamma 校正后的覆盖率。
#[cfg(not(target_os = "ios"))]
pub(in crate::text) fn gamma_table(
    cache: &mut HashMap<u32, Box<[u8; 256]>>,
    gamma: f32,
) -> &[u8; 256] {
    cache.entry(gamma.to_bits()).or_insert_with(|| {
        let mut table = [0u8; 256];
        for (i, out) in table.iter_mut().enumerate() {
            *out = ((i as f32 / 255.0).powf(gamma) * 255.0).round() as u8;
        }
        Box::new(table)
    })
}

impl TextPainter {
    /// 把文字画到 `(x, y)`，`y` 是行框顶边，一行到底。返回宽度。
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        x: f32,
        y: f32,
    ) -> f32 {
        self.draw_within(canvas, text, style, (x, y), None)
    }

    /// 同 [`Self::draw`]，按 `width` 折行（`None` 不折）。
    pub fn draw_within(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        (x, y): (f32, f32),
        width: Option<f32>,
    ) -> f32 {
        self.draw_colored(canvas, text, style, (x, y), width, &[])
    }

    /// 同 [`Self::draw_within`]，`spans` 非空时各片段用各自的颜色（见 [`crate::Visual::RichText`]）。
    pub fn draw_colored(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        (x, y): (f32, f32),
        width: Option<f32>,
        spans: &[(Range<usize>, Color)],
    ) -> f32 {
        #[cfg(target_os = "ios")]
        {
            let _ = width;
            let family = self.resolved_family(style).map(str::to_owned);
            self.coretext
                .draw(canvas, text, style, family.as_deref(), spans, (x, y))
        }
        #[cfg(not(target_os = "ios"))]
        {
            if spans.is_empty() {
                return self.draw_plain(canvas, text, style, (x, y), width);
            }
            self.shape_colored(text, style, width, spans);
            if let Some((stroke_width, stroke_color)) = style.stroke {
                self.draw_stroke(canvas, style, x, y, stroke_width, stroke_color);
            }
            let gamma = *gamma_table(&mut self.gamma_tables, style.gamma);
            let mut active_color = style.color;
            let mut active_table = premultiply_table_gamma(active_color, &gamma);
            #[cfg(target_os = "macos")]
            let family = self.resolved_family(style).map(str::to_owned);
            let mut width = 0.0_f32;
            let mut last_line: Option<(f32, f32)> = None;
            for run in self.buffer.layout_runs() {
                // 每个字形画完把它那份字距累加到后面所有字形的 x 上
                let mut tracked = 0.0_f32;
                for glyph in run.glyphs {
                    #[cfg(target_os = "macos")]
                    if let Some(cluster) = self.coretext_cluster(run.text, glyph) {
                        let draw_x = x + tracked + glyph.x;
                        let baseline_y = y + run.line_y;
                        let color = glyph
                            .color_opt
                            .map_or(style.color, |c| Color::rgba(c.r(), c.g(), c.b(), c.a()));
                        let mut ct_style = *style;
                        ct_style.color = color;
                        let ct = self.coretext_fallback.get_or_insert_with(|| {
                            crate::text::coretext::CoreTextBackend::new(&self.locale)
                        });
                        let ct_width = ct.measure(cluster, &ct_style, family.as_deref()).width;
                        tracked += ct_width - glyph.w;
                        ct.draw_at_baseline(
                            canvas,
                            cluster,
                            &ct_style,
                            family.as_deref(),
                            draw_x,
                            baseline_y,
                        );
                        continue;
                    }
                    let physical = physical_glyph(glyph, x + tracked, y);
                    tracked +=
                        tracking_px(&self.font_system, &mut self.tracking, glyph.font_id, style);
                    if is_colr_font(
                        &self.font_system,
                        &mut self.colr_fonts,
                        physical.cache_key.font_id,
                    ) {
                        let color = glyph
                            .color_opt
                            .map_or(style.color, |c| Color::rgba(c.r(), c.g(), c.b(), c.a()));
                        if let Some(bmp) = colr_bitmap(
                            &self.font_system,
                            &mut self.colr_palettes,
                            &mut self.colr_cache,
                            physical.cache_key,
                            color,
                        ) {
                            let gx = physical.x + bmp.left;
                            let gy = run.line_y.round() as i32 + physical.y - bmp.top;
                            canvas.composite(gx, gy, &bmp.pixmap);
                            continue;
                        }
                    }
                    if self.cache.image_cache.len() >= SWASH_CACHE_LIMIT {
                        self.cache.image_cache.clear();
                    }
                    let Some(image) = self
                        .cache
                        .get_image(&mut self.font_system, physical.cache_key)
                    else {
                        continue;
                    };
                    let gx = physical.x + image.placement.left;
                    let gy = run.line_y.round() as i32 + physical.y - image.placement.top;
                    let (w, h) = (image.placement.width, image.placement.height);
                    match image.content {
                        SwashContent::Mask => {
                            let color = glyph
                                .color_opt
                                .map_or(style.color, |c| Color::rgba(c.r(), c.g(), c.b(), c.a()));
                            if color != active_color {
                                active_color = color;
                                active_table = premultiply_table_gamma(color, &gamma);
                            }
                            canvas.blend_mask_gamma(
                                (gx, gy),
                                (w, h),
                                &image.data,
                                &gamma,
                                &active_table,
                                active_color,
                            );
                        }
                        SwashContent::Color => canvas.blend_rgba(gx, gy, w, h, &image.data),
                        // 没有申请亚像素格式，不会出现
                        SwashContent::SubpixelMask => {}
                    }
                }
                width = width.max(run.line_w + tracked);
                last_line = Some((y + run.line_y, run.line_w + tracked));
            }
            draw_decoration(canvas, style, x, last_line);
            width
        }
    }

    /// 纯色文字快路径：复用排版阶段已缓存的整形结果，且整段文字只建一次栈上查表。
    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn draw_plain(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        (x, y): (f32, f32),
        width: Option<f32>,
    ) -> f32 {
        let shaped = self.shaped_text(text, style, width);
        if let Some((stroke_width, stroke_color)) = style.stroke {
            self.draw_stroke_runs(canvas, &shaped.runs, x, y, stroke_width, stroke_color);
        }
        let gamma = *gamma_table(&mut self.gamma_tables, style.gamma);
        let table = premultiply_table_gamma(style.color, &gamma);
        #[cfg(target_os = "macos")]
        let family = self.resolved_family(style).map(str::to_owned);
        let mut max_width = 0.0_f32;
        let mut last_line: Option<(f32, f32)> = None;
        for run in &shaped.runs {
            let mut tracked = 0.0_f32;
            let line_y_round = run.line_y.round() as i32;
            for item in &run.glyphs {
                #[cfg(target_os = "macos")]
                if let Some(cluster) = item.fallback_text.as_deref() {
                    let draw_x = x + tracked + item.glyph.x;
                    let baseline_y = y + run.line_y;
                    tracked += item.tracking;
                    let ct = self.coretext_fallback.get_or_insert_with(|| {
                        crate::text::coretext::CoreTextBackend::new(&self.locale)
                    });
                    ct.draw_at_baseline(
                        canvas,
                        cluster,
                        style,
                        family.as_deref(),
                        draw_x,
                        baseline_y,
                    );
                    continue;
                }
                let physical = physical_glyph(&item.glyph, x + tracked, y);
                tracked += item.tracking;
                if is_colr_font(
                    &self.font_system,
                    &mut self.colr_fonts,
                    physical.cache_key.font_id,
                ) && let Some(bmp) = colr_bitmap(
                    &self.font_system,
                    &mut self.colr_palettes,
                    &mut self.colr_cache,
                    physical.cache_key,
                    style.color,
                ) {
                    let gx = physical.x + bmp.left;
                    let gy = line_y_round + physical.y - bmp.top;
                    canvas.composite(gx, gy, &bmp.pixmap);
                    continue;
                }
                if self.cache.image_cache.len() >= SWASH_CACHE_LIMIT {
                    self.cache.image_cache.clear();
                }
                let Some(image) = self
                    .cache
                    .get_image(&mut self.font_system, physical.cache_key)
                else {
                    continue;
                };
                let gx = physical.x + image.placement.left;
                let gy = line_y_round + physical.y - image.placement.top;
                let (w, h) = (image.placement.width, image.placement.height);
                match image.content {
                    SwashContent::Mask => {
                        canvas.blend_mask_gamma(
                            (gx, gy),
                            (w, h),
                            &image.data,
                            &gamma,
                            &table,
                            style.color,
                        );
                    }
                    SwashContent::Color => canvas.blend_rgba(gx, gy, w, h, &image.data),
                    SwashContent::SubpixelMask => {}
                }
            }
            max_width = max_width.max(run.line_w + tracked);
            last_line = Some((y + run.line_y, run.line_w + tracked));
        }
        draw_decoration(canvas, style, x, last_line);
        max_width
    }

    /// 描边：整段文字的字形轮廓拼成一条路径，按两倍宽描一次（字形随后压在上面，露出来的就是向外的宽度）。
    /// 一条路径描一次，半透明的描边在字形相交处不会叠深。没有轮廓的字形（位图 emoji）不描。
    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn draw_stroke(
        &mut self,
        canvas: &mut Canvas,
        style: &TextStyle,
        x: f32,
        y: f32,
        width: f32,
        color: Color,
    ) {
        #[cfg(target_os = "macos")]
        let family = self.resolved_family(style).map(str::to_owned);
        let mut path = tiny_skia::PathBuilder::new();
        for run in self.buffer.layout_runs() {
            let baseline = y + run.line_y.round();
            let mut tracked = 0.0_f32;
            for glyph in run.glyphs {
                #[cfg(target_os = "macos")]
                if let Some(cluster) = self.coretext_cluster(run.text, glyph) {
                    let ct = self.coretext_fallback.get_or_insert_with(|| {
                        crate::text::coretext::CoreTextBackend::new(&self.locale)
                    });
                    let ct_width = ct.measure(cluster, style, family.as_deref()).width;
                    tracked += ct_width - glyph.w;
                    continue;
                }
                let physical = physical_glyph(glyph, x + tracked, y);
                let origin_x = x + tracked + glyph.x + glyph.font_size * glyph.x_offset;
                let origin_y = baseline + glyph.y - glyph.font_size * glyph.y_offset;
                tracked += tracking_px(&self.font_system, &mut self.tracking, glyph.font_id, style);
                append_outline(
                    &mut self.cache,
                    &mut self.font_system,
                    physical.cache_key,
                    origin_x,
                    origin_y,
                    &mut path,
                );
            }
        }
        if let Some(path) = path.finish() {
            canvas.stroke_outline(&path, width * 2.0, color);
        }
    }

    /// 按缓存的整形结果描边，同 [`Self::draw_stroke`]。
    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn draw_stroke_runs(
        &mut self,
        canvas: &mut Canvas,
        runs: &[ShapedRun],
        x: f32,
        y: f32,
        width: f32,
        color: Color,
    ) {
        let mut path = tiny_skia::PathBuilder::new();
        for run in runs {
            let baseline = y + run.line_y.round();
            let mut tracked = 0.0_f32;
            for item in &run.glyphs {
                #[cfg(target_os = "macos")]
                if item.fallback_text.is_some() {
                    tracked += item.tracking;
                    continue;
                }
                let glyph = &item.glyph;
                let physical = physical_glyph(glyph, x + tracked, y);
                let origin_x = x + tracked + glyph.x + glyph.font_size * glyph.x_offset;
                let origin_y = baseline + glyph.y - glyph.font_size * glyph.y_offset;
                tracked += item.tracking;
                append_outline(
                    &mut self.cache,
                    &mut self.font_system,
                    physical.cache_key,
                    origin_x,
                    origin_y,
                    &mut path,
                );
            }
        }
        if let Some(path) = path.finish() {
            canvas.stroke_outline(&path, width * 2.0, color);
        }
    }
}
