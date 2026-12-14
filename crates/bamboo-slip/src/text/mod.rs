//! 文字测绘：cosmic-text 整形 + swash 栅格，单行、像素坐标；普通字形走覆盖率遮罩，彩色 emoji 走 RGBA 位图。

mod decoration;
pub mod font;
mod locale;
mod measure_key;
mod shaped;
mod size;
mod style;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cosmic_text::fontdb::{Family, ID};
use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent};

use crate::canvas::{Canvas, premultiply_table_gamma};
use crate::color::Color;
use crate::fonts::{FontLibrary, Trak, UI_FAMILY, WeightAliases, drawable};

pub use decoration::Decoration;
pub use size::TextSize;
pub use style::TextStyle;

use font::{FamilyList, FamilyTable};
use measure_key::MeasureKey;
use shaped::{ShapedGlyph, ShapedRun, ShapedText};

/// 整形缓存的上限，满了整个清掉（设置页一屏的文字在几百条以内）。
const MEASURED_LIMIT: usize = 4096;

/// 截短文字时补在末尾的省略号。
const ELLIPSIS: &str = "…";

pub struct TextPainter {
    /// 字体库与回退链。
    font_system: FontSystem,

    /// 字形位图缓存（按字体、字号、亚像素位移）。
    cache: SwashCache,

    /// 复用的单行缓冲。
    buffer: Buffer,

    /// 每张字体的字距表（没有的记 `None`），按字形所用字体各查各的，与 CoreText 一致。
    tracking: HashMap<ID, Option<Trak>>,

    /// 覆盖率 gamma 查找表，按 gamma 值缓存。
    gamma_tables: HashMap<u32, Box<[u8; 256]>>,

    /// 当前的字族表；换了表或加载了新字体就重新挑。
    families: Option<Arc<FamilyTable>>,

    /// 字族表每条回退链挑中的字族名（字体库里的写法），`None` 用界面字体。
    resolved: Vec<Option<String>>,

    /// 要求加载过的字体文件（加载失败的也记，不反复试）。
    loaded: HashSet<PathBuf>,

    /// 整形缓存：外层按样式与折行宽、内层按文字，排版量宽与绘制共用同一遍整形。字体、字族、光学字号变了就清。
    shaped: HashMap<MeasureKey, HashMap<String, Arc<ShapedText>>>,

    /// [`Self::shaped`] 里的总条目数，满 [`MEASURED_LIMIT`] 时整表清掉。
    shaped_count: usize,

    /// 给字族补的缺档字重，加载了新字体就重补。
    weight_aliases: WeightAliases,

    /// 系统字体（各地区版本都在），换 locale 时从它重建 [`Self::font_system`]。
    library: FontLibrary,

    /// 当前的 locale，决定汉字用哪个地区的字形。
    locale: String,

    /// 光学字号（点），换 locale 重建字体系统后要重新设上。
    optical_size: Option<f32>,
}

impl TextPainter {
    pub fn new(library: FontLibrary) -> Self {
        let locale = library.locale().to_owned();
        let mut font_system = library.font_system(&locale);
        let mut weight_aliases = WeightAliases::default();
        weight_aliases.refresh(font_system.db_mut());
        let buffer = Buffer::new(&mut font_system, Metrics::new(16.0, 19.0));
        Self {
            font_system,
            cache: SwashCache::new(),
            buffer,
            tracking: HashMap::new(),
            gamma_tables: HashMap::new(),
            families: None,
            resolved: Vec::new(),
            loaded: HashSet::new(),
            shaped: HashMap::new(),
            shaped_count: 0,
            weight_aliases,
            library,
            locale,
            optical_size: None,
        }
    }

    fn clear_shaped(&mut self) {
        self.shaped.clear();
        self.shaped_count = 0;
    }

    /// 字体库里有没有这个字族（不分大小写）。
    pub fn has_family(&self, name: &str) -> bool {
        self.family_name(name).is_some()
    }

    /// 字体库里这个字族的写法。
    fn family_name(&self, name: &str) -> Option<String> {
        self.font_system.db().faces().find_map(|face| {
            face.families
                .iter()
                .find(|(family, _)| family.eq_ignore_ascii_case(name))
                .map(|(family, _)| family.clone())
        })
    }

    /// 加载字体文件；每个文件只试一次。加载了新文件就重新挑字族。
    pub fn load_fonts(&mut self, paths: &[PathBuf]) {
        let mut added = false;
        for path in paths {
            if !self.loaded.insert(path.clone()) {
                continue;
            }
            added |= load_font(&mut self.font_system, path);
        }
        if added {
            self.weight_aliases.refresh(self.font_system.db_mut());
            self.families = None;
            self.clear_shaped();
        }
    }

    /// 换成这张字族表：每条回退链挑第一个字体库里有的字族，同一张表不重挑。
    pub fn use_families(&mut self, families: &Arc<FamilyTable>) {
        if self
            .families
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, families))
        {
            return;
        }
        self.resolved = families
            .chains()
            .iter()
            .map(|chain| {
                for name in &chain.0 {
                    if FamilyList::is_system(name) {
                        return None;
                    }
                    if let Some(found) = self.family_name(name) {
                        return Some(found);
                    }
                }
                tracing::debug!(chain = ?chain.0, "回退链里的字体都没装，用界面字体");
                None
            })
            .collect();
        self.families = Some(Arc::clone(families));
        self.clear_shaped();
    }

    /// 光学字号（点）：SF 这类带 `opsz` 轴的字体在小字号用文本视觉尺寸，CoreText 对系统字体自动做，这里要显式给。
    /// 现在是整个画笔一个值（cosmic-text 的字体实例缓存没按它分键），界面里的小字号都在 20 pt 以下，落到同一档。
    pub fn set_optical_size(&mut self, points: Option<f32>) {
        self.optical_size = points;
        self.font_system.set_optical_size(points);
        self.clear_shaped();
    }

    /// 一段文字的宽高（像素），一行到底。高度就是行高。
    pub fn measure(&mut self, text: &str, style: &TextStyle) -> TextSize {
        self.measure_within(text, style, None)
    }

    /// 按 `width` 折行后的宽高（像素）：宽是最长那行，高是行数乘行高。`None` 不折行。
    pub fn measure_within(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextSize {
        self.shaped_text(text, style, width).size
    }

    /// 单行文字各字符边界离行首的 x（像素，长度为字符数 + 1，首项 0、末项总宽）：一遍整形算出，供点击定位光标用。
    pub fn char_edges(&mut self, text: &str, style: &TextStyle) -> Vec<f32> {
        let byte_offsets: Vec<usize> = text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([text.len()])
            .collect();
        let count = byte_offsets.len() - 1;
        if count == 0 {
            return vec![0.0];
        }
        let shaped = self.shaped_text(text, style, None);
        let mut edges = vec![f32::NAN; count + 1];
        edges[0] = 0.0;
        for run in &shaped.runs {
            let mut tracked = 0.0_f32;
            for item in &run.glyphs {
                let glyph = &item.glyph;
                let g_left = glyph.x + tracked;
                let g_right = g_left + glyph.w + item.tracking;
                let c_start = byte_offsets.partition_point(|&b| b < glyph.start);
                let c_end = byte_offsets.partition_point(|&b| b < glyph.end);
                if c_end > c_start && c_end <= count {
                    let span = (c_end - c_start) as f32;
                    for k in 1..=(c_end - c_start) {
                        edges[c_start + k] = g_left + (g_right - g_left) * (k as f32 / span);
                    }
                }
                tracked += item.tracking;
            }
        }
        let mut prev = 0.0_f32;
        for edge in &mut edges[1..count] {
            if edge.is_nan() || *edge < prev {
                *edge = prev;
            } else {
                prev = *edge;
            }
        }
        edges[count] = shaped.size.width;
        edges
    }

    /// 查或算一段纯文本的整形结果（含尺寸与全部字形）。
    fn shaped_text(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Arc<ShapedText> {
        let key = MeasureKey::new(style, width);
        if let Some(cached) = self.shaped.get(&key).and_then(|by_text| by_text.get(text)) {
            return Arc::clone(cached);
        }
        let shaped = Arc::new(self.shape_uncached(text, style, width));
        if self.shaped_count >= MEASURED_LIMIT {
            self.clear_shaped();
        }
        self.shaped
            .entry(key)
            .or_default()
            .insert(text.to_owned(), Arc::clone(&shaped));
        self.shaped_count += 1;
        shaped
    }

    fn shape_uncached(&mut self, text: &str, style: &TextStyle, wrap: Option<f32>) -> ShapedText {
        self.shape(text, style, wrap);
        let mut width = 0.0_f32;
        let mut baseline = None;
        let mut lines = 0_u16;
        let mut runs = Vec::new();
        for run in self.buffer.layout_runs() {
            lines += 1;
            baseline.get_or_insert(run.line_y.round());
            let mut tracked = 0.0_f32;
            let mut glyphs = Vec::with_capacity(run.glyphs.len());
            for glyph in run.glyphs {
                let tracking =
                    tracking_px(&self.font_system, &mut self.tracking, glyph.font_id, style);
                tracked += tracking;
                glyphs.push(ShapedGlyph {
                    glyph: glyph.clone(),
                    tracking,
                });
            }
            width = width.max(run.line_w + tracked);
            runs.push(ShapedRun {
                line_y: run.line_y,
                line_w: run.line_w,
                glyphs,
            });
        }
        let size = TextSize {
            width,
            // 不折行的文字按一行算高（换行符也不撑高，与以前一致）
            height: style.line_height * f32::from(if style.wrap { lines.max(1) } else { 1 }),
            baseline: baseline.unwrap_or(0.0),
        };
        ShapedText { size, runs }
    }

    /// 一行放进 `width` 像素：放得下原样返回，放不下截到能放下的最长前缀再补「…」（一个字都放不下就只剩「…」）。
    pub fn fit<'a>(&mut self, text: &'a str, style: &TextStyle, width: f32) -> Cow<'a, str> {
        // 量出来的宽与布局给的宽可能差一点舍入，放宽半个像素
        let width = width + 0.5;
        if self.measure(text, style).width <= width {
            return Cow::Borrowed(text);
        }
        let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(1).collect();
        // 二分找最长的放得下的前缀（`ends[i]` 是前 i + 1 个字的结尾）
        let (mut low, mut high) = (0, ends.len());
        while low < high {
            let middle = (low + high).div_ceil(2);
            let candidate = format!("{}{ELLIPSIS}", &text[..ends[middle - 1]]);
            if self.measure(&candidate, style).width <= width {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        let prefix = if low == 0 { "" } else { &text[..ends[low - 1]] };
        Cow::Owned(format!("{}{ELLIPSIS}", prefix.trim_end()))
    }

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
        let mut width = 0.0_f32;
        let mut last_line: Option<(f32, f32)> = None;
        for run in self.buffer.layout_runs() {
            // 每个字形画完把它那份字距累加到后面所有字形的 x 上
            let mut tracked = 0.0_f32;
            for glyph in run.glyphs {
                let physical = physical_glyph(glyph, x + tracked, y);
                tracked += tracking_px(&self.font_system, &mut self.tracking, glyph.font_id, style);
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

    /// 纯色文字快路径：复用排版阶段已缓存的整形结果，且整段文字只建一次栈上查表。
    fn draw_plain(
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
        let mut max_width = 0.0_f32;
        let mut last_line: Option<(f32, f32)> = None;
        for run in &shaped.runs {
            let mut tracked = 0.0_f32;
            let line_y_round = run.line_y.round() as i32;
            for item in &run.glyphs {
                let physical = physical_glyph(&item.glyph, x + tracked, y);
                tracked += item.tracking;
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
    fn draw_stroke(
        &mut self,
        canvas: &mut Canvas,
        style: &TextStyle,
        x: f32,
        y: f32,
        width: f32,
        color: Color,
    ) {
        let mut path = tiny_skia::PathBuilder::new();
        for run in self.buffer.layout_runs() {
            let baseline = y + run.line_y.round();
            let mut tracked = 0.0_f32;
            for glyph in run.glyphs {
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
    fn draw_stroke_runs(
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

    /// 每个字形用的字族名（相邻相同的合并），拿来核对中日字形与 emoji 回退到了哪家字体。
    pub fn trace_families(&mut self, text: &str, style: &TextStyle) -> Vec<String> {
        self.shape(text, style, None);
        let mut names: Vec<String> = Vec::new();
        for run in self.buffer.layout_runs() {
            for glyph in run.glyphs {
                let name = self
                    .font_system
                    .db()
                    .face(glyph.font_id)
                    .and_then(|face| face.families.first().map(|(n, _)| n.clone()))
                    .unwrap_or_else(|| "?".to_owned());
                if names.last() != Some(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    fn shape(&mut self, text: &str, style: &TextStyle, width: Option<f32>) {
        self.shape_colored(text, style, width, &[]);
    }

    fn shape_colored(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
        spans: &[(Range<usize>, Color)],
    ) {
        let family = match self.resolved.get(usize::from(style.family.0)) {
            Some(Some(name)) => Family::Name(name),
            _ => UI_FAMILY,
        };
        let attrs = Attrs::new()
            .family(family)
            .weight(cosmic_text::Weight(style.weight.0))
            .style(if style.italic {
                Style::Italic
            } else {
                Style::Normal
            })
            .color(style.color.to_cosmic());
        self.buffer
            .set_metrics(Metrics::new(style.size, style.line_height));
        self.buffer.set_size(width, None);
        if spans.is_empty() {
            self.buffer.set_text(text, &attrs, Shaping::Advanced, None);
        } else {
            self.buffer.set_rich_text(
                spans.iter().map(|(range, color)| {
                    (&text[range.clone()], attrs.clone().color(color.to_cosmic()))
                }),
                &attrs,
                Shaping::Advanced,
                None,
            );
        }
        self.buffer.shape_until_scroll(&mut self.font_system, false);
    }
}

fn draw_decoration(canvas: &mut Canvas, style: &TextStyle, x: f32, last_line: Option<(f32, f32)>) {
    if let (Some(decoration), Some((baseline, line_width))) = (style.decoration, last_line) {
        canvas.fill_rect(
            x,
            baseline + style.size * decoration.offset(),
            line_width,
            Decoration::thickness(style.size),
            style.color,
        );
    }
}

/// 算字形的物理整数位置与亚像素档位：把负坐标先平移整数像素到非负区再算，
/// 避免 `cosmic-text` 内部按 `trunc / fract` 对负坐标产生 1 像素偏移（脏矩形局部重画与滚动裁剪时都需与整张画逐像素一致）。
#[inline]
fn physical_glyph(glyph: &cosmic_text::LayoutGlyph, x: f32, y: f32) -> cosmic_text::PhysicalGlyph {
    let shift_x = if x < 0.0 { (-x).ceil() as i32 } else { 0 };
    let shift_y = if y < 0.0 { (-y).ceil() as i32 } else { 0 };
    let mut physical = glyph.physical((x + shift_x as f32, y + shift_y as f32), 1.0);
    physical.x -= shift_x;
    physical.y -= shift_y;
    physical
}

fn append_outline(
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

/// 文件能解析、有 swash 能画的轮廓（见 [`drawable`]）就加载进字体库；返回是否加载了。
fn load_font(font_system: &mut FontSystem, path: &Path) -> bool {
    if !drawable(path) {
        tracing::warn!(path = %path.display(), "字体文件不存在、读不进来或没有能画的轮廓，跳过");
        return false;
    }
    match font_system.db_mut().load_font_file(path) {
        Ok(()) => {
            tracing::debug!(path = %path.display(), "加载字体文件");
            true
        }
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "字体文件读不进来");
            false
        }
    }
}

/// 某张字体在这个字号下每个字形要加的间距（像素）；第一次用到时解析它的 `trak` 表。
/// 折行的段落不加：cosmic-text 折行时不知道这份间距，加了会超出折行宽度。
fn tracking_px(
    font_system: &FontSystem,
    cache: &mut HashMap<ID, Option<Trak>>,
    font_id: ID,
    style: &TextStyle,
) -> f32 {
    if style.wrap {
        return 0.0;
    }
    let trak = cache.entry(font_id).or_insert_with(|| {
        font_system
            .db()
            .with_face_data(font_id, Trak::parse)
            .flatten()
    });
    trak.as_ref()
        .map_or(0.0, |trak| trak.tracking_em(style.points) * style.size)
}

/// 覆盖率 → gamma 校正后的覆盖率。
fn gamma_table(cache: &mut HashMap<u32, Box<[u8; 256]>>, gamma: f32) -> &[u8; 256] {
    cache.entry(gamma.to_bits()).or_insert_with(|| {
        let mut table = [0u8; 256];
        for (i, out) in table.iter_mut().enumerate() {
            *out = ((i as f32 / 255.0).powf(gamma) * 255.0).round() as u8;
        }
        Box::new(table)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::FontLibrary;
    use crate::text::font::FontSpec;

    #[test]
    fn char_edges_are_monotonic_and_match_total_width() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        let style = TextStyle::new(FontSpec::new(24.0, 30.0), 12.0, Color::rgb(0, 0, 0), 1.0);
        assert_eq!(painter.char_edges("", &style), vec![0.0]);
        for sample in ["ni'hao", "今天天气", "kai'fa;kf"] {
            let edges = painter.char_edges(sample, &style);
            let total = painter.measure(sample, &style).width;
            assert_eq!(edges.len(), sample.chars().count() + 1);
            assert_eq!(edges[0], 0.0);
            assert_eq!(*edges.last().unwrap(), total);
            assert!(
                edges.windows(2).all(|pair| pair[0] <= pair[1]),
                "non-monotonic edges for {sample}: {edges:?}"
            );
            assert!(total > 0.0);
        }
    }
}
