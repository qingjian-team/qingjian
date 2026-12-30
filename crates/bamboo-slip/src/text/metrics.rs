//! 文字测量：宽度、按宽度截断、逐字边界与排版缓存。

use std::borrow::Cow;
#[cfg(not(target_os = "ios"))]
use std::ops::Range;
#[cfg(not(target_os = "ios"))]
use std::sync::Arc;

#[cfg(not(target_os = "ios"))]
use cosmic_text::fontdb::Family;
#[cfg(not(target_os = "ios"))]
use cosmic_text::{Attrs, Metrics, Shaping, Style};

#[cfg(not(target_os = "ios"))]
use crate::color::Color;
#[cfg(not(target_os = "ios"))]
use crate::fonts::{UI_FAMILY, covers_han, han_family};
use crate::text::size::TextSize;
use crate::text::style::TextStyle;

#[cfg(not(target_os = "ios"))]
use crate::text::latin;
#[cfg(not(target_os = "ios"))]
use crate::text::measure_key::MeasureKey;
#[cfg(not(target_os = "ios"))]
use crate::text::quotes;
#[cfg(not(target_os = "ios"))]
use crate::text::shaped::{ShapedGlyph, ShapedRun, ShapedText};

use crate::text::ELLIPSIS;
#[cfg(not(target_os = "ios"))]
use crate::text::MEASURED_LIMIT;
use crate::text::TextPainter;
#[cfg(not(target_os = "ios"))]
use crate::text::tracking_px;

impl TextPainter {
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
        #[cfg(target_os = "ios")]
        {
            let _ = width;
            let family = self.resolved_family(style).map(str::to_owned);
            self.coretext.measure(text, style, family.as_deref())
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.shaped_text(text, style, width).size
        }
    }

    /// 单行文字各字符边界离行首的 x（像素，长度为字符数 + 1，首项 0、末项总宽）：一遍整形算出，供点击定位光标用。
    pub fn char_edges(&mut self, text: &str, style: &TextStyle) -> Vec<f32> {
        #[cfg(target_os = "ios")]
        {
            let family = self.resolved_family(style).map(str::to_owned);
            self.coretext.char_edges(text, style, family.as_deref())
        }
        #[cfg(not(target_os = "ios"))]
        {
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
    }

    /// 查或算一段纯文本的整形结果（含尺寸与全部字形）。
    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn shaped_text(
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

    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn shape_uncached(
        &mut self,
        text: &str,
        style: &TextStyle,
        wrap: Option<f32>,
    ) -> ShapedText {
        self.shape(text, style, wrap);
        #[cfg(target_os = "macos")]
        let family = self.resolved_family(style).map(str::to_owned);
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
                #[cfg(target_os = "macos")]
                if let Some(cluster) = self.coretext_cluster(run.text, glyph) {
                    let ct = self.coretext_fallback.get_or_insert_with(|| {
                        crate::text::coretext::CoreTextBackend::new(&self.locale)
                    });
                    let ct_width = ct.measure(cluster, style, family.as_deref()).width;
                    let tracking = ct_width - glyph.w;
                    tracked += tracking;
                    glyphs.push(ShapedGlyph {
                        glyph: glyph.clone(),
                        tracking,
                        fallback_text: Some(cluster.into()),
                    });
                    continue;
                }
                let tracking =
                    tracking_px(&self.font_system, &mut self.tracking, glyph.font_id, style);
                tracked += tracking;
                glyphs.push(ShapedGlyph {
                    glyph: glyph.clone(),
                    tracking,
                    #[cfg(target_os = "macos")]
                    fallback_text: None,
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

    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn shape(&mut self, text: &str, style: &TextStyle, width: Option<f32>) {
        self.shape_colored(text, style, width, &[]);
    }

    #[cfg(not(target_os = "ios"))]
    pub(in crate::text) fn shape_colored(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
        spans: &[(Range<usize>, Color)],
    ) {
        let resolved = self.resolved.get(usize::from(style.family.0));
        let family = resolved
            .and_then(|family| family.main.as_deref())
            .map_or(UI_FAMILY, Family::Name);
        let latin = resolved.and_then(|family| family.latin.as_deref());
        let quotes = quotes::han_quotes(text);
        let quote_family = (!quotes.is_empty())
            .then(|| self.quote_family(&family))
            .flatten();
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
        if latin.is_some() || quote_family.is_some() {
            let whole = [(0..text.len(), style.color)];
            let spans = if spans.is_empty() { &whole } else { spans };
            let quote_family = quote_family.as_deref().map_or(family, Family::Name);
            let mut pieces = Vec::new();
            for (range, color) in spans {
                for (run, is_latin) in latin_runs(text, range, latin.is_some()) {
                    let family = match latin {
                        Some(latin) if is_latin => Family::Name(latin),
                        _ => family,
                    };
                    for (piece, is_quote) in split_by(run, &quotes) {
                        let family = if is_quote { quote_family } else { family };
                        pieces.push((&text[piece], family, *color));
                    }
                }
            }
            self.buffer.set_rich_text(
                pieces.into_iter().map(|(piece, family, color)| {
                    (piece, attrs.clone().family(family).color(color.to_cosmic()))
                }),
                &attrs,
                Shaping::Advanced,
                None,
            );
        } else if spans.is_empty() {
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
        self.resolve_missing_glyphs(style);
    }

    /// 中文里的弯引号用哪个字族：正文字族自己有汉字时跟着它（`None`），否则用回退汉字的那一家。
    #[cfg(not(target_os = "ios"))]
    fn quote_family(&self, main: &Family<'_>) -> Option<String> {
        let db = self.font_system.db();
        let name = db.family_name(main);
        let own_han = db
            .faces()
            .filter(|face| face.families.iter().any(|(family, _)| family == name))
            .any(|face| covers_han(db, face.id));
        if own_han { None } else { han_family(db) }
    }

    /// 每个字形用的字族名（相邻相同的合并），拿来核对中日字形与 emoji 回退到了哪家字体。
    pub fn trace_families(&mut self, text: &str, style: &TextStyle) -> Vec<String> {
        #[cfg(target_os = "ios")]
        {
            let family = self.resolved_family(style).map(str::to_owned);
            self.coretext.trace_families(text, style, family.as_deref())
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.shape(text, style, None);
            #[cfg(target_os = "macos")]
            let family = self.resolved_family(style).map(str::to_owned);
            let mut names: Vec<String> = Vec::new();
            for run in self.buffer.layout_runs() {
                for glyph in run.glyphs {
                    #[cfg(target_os = "macos")]
                    if let Some(cluster) = self.coretext_cluster(run.text, glyph) {
                        let ct = self.coretext_fallback.get_or_insert_with(|| {
                            crate::text::coretext::CoreTextBackend::new(&self.locale)
                        });
                        for name in ct.trace_families(cluster, style, family.as_deref()) {
                            if names.last() != Some(&name) {
                                names.push(name);
                            }
                        }
                        continue;
                    }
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
    }
}

/// `range` 这一段按拉丁与否切开，区间换算回整段文字；`split` 关着时整段算一片。
#[cfg(not(target_os = "ios"))]
fn latin_runs(text: &str, range: &Range<usize>, split: bool) -> Vec<(Range<usize>, bool)> {
    if !split {
        return vec![(range.clone(), false)];
    }
    latin::runs(&text[range.clone()])
        .into_iter()
        .map(|(run, is_latin)| (range.start + run.start..range.start + run.end, is_latin))
        .collect()
}

/// 把 `run` 按 `marked`（升序、不重叠）切开：每片是否落在标出的区间里。
#[cfg(not(target_os = "ios"))]
fn split_by(run: Range<usize>, marked: &[Range<usize>]) -> Vec<(Range<usize>, bool)> {
    let mut pieces = Vec::new();
    let mut at = run.start;
    for mark in marked {
        let (start, end) = (mark.start.max(at), mark.end.min(run.end));
        if start >= end {
            continue;
        }
        if at < start {
            pieces.push((at..start, false));
        }
        pieces.push((start..end, true));
        at = end;
    }
    if at < run.end {
        pieces.push((at..run.end, false));
    }
    pieces
}
