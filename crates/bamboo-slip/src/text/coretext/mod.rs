//! Apple CoreText 文字测绘与栅格化后端（iOS 默认后端；macOS 上作为缺字按需回退与 `hvgl` 栅格兜底）。
//! 原生支持 Apple 苹方 `hvgl` 轮廓与 Apple Color Emoji `emjc` 位图，并按字节上限控制缓存内存。
//!
//! 所有权约定：名字带 `Create` / `Copy` 的调用返回的引用归调用方，各自 `CFRelease` 一次；`Get` 返回的是借用，不释放。
//! 下面的 `unsafe` 调用只要守住这条、且不把已释放的引用再传进去就是安全的，逐处不再重复说明。

mod cached_raster;
mod cf;
mod font_key;
mod metrics_key;
mod raster_key;
mod sys;
#[cfg(target_os = "macos")]
mod system_fallback_font;

#[cfg(test)]
mod tests;

use self::sys::{
    CFArrayGetCount, CFArrayGetValueAtIndex, CFAttributedStringCreate,
    CFAttributedStringCreateMutableCopy, CFAttributedStringSetAttribute, CFDictionaryCreate,
    CFDictionaryGetValue, CFIndex, CFRelease, CFStringRef, CFTypeRef,
    CFURLCreateWithFileSystemPath, CGBitmapContextCreate, CGColorSpaceCreateDeviceRGB,
    CGColorSpaceRef, CGColorSpaceRelease, CGContextRelease, CGContextSetAllowsAntialiasing,
    CGContextSetAllowsFontSmoothing, CGContextSetAllowsFontSubpixelPositioning,
    CGContextSetShouldAntialias, CGContextSetShouldSmoothFonts,
    CGContextSetShouldSubpixelPositionFonts, CGContextSetTextPosition, CGFloat,
    CTFontCopyFamilyName, CTFontCreateUIFontForLanguage, CTFontCreateWithName,
    CTFontDescriptorCopyAttribute, CTFontDescriptorRef, CTFontManagerCreateFontDescriptorsFromURL,
    CTFontManagerRegisterFontsForURL, CTFontRef, CTLineCreateWithAttributedString, CTLineDraw,
    CTLineGetGlyphRuns, CTLineGetOffsetForStringIndex, CTLineGetTypographicBounds, CTLineRef,
    CTRunGetAttributes, CTRunRef, K_CF_URL_POSIX_PATH_STYLE, K_CG_BITMAP_BYTE_ORDER_32_BIG,
    K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST, K_CT_FONT_MANAGER_SCOPE_PROCESS, K_CT_FONT_UI_FONT_SYSTEM,
    kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks, kCTFontAttributeName,
    kCTFontFamilyNameAttribute, kCTForegroundColorAttributeName, kCTLanguageAttributeName,
};
#[cfg(target_os = "macos")]
use self::sys::{
    CFRange, CFURLCopyFileSystemPath, CFURLRef, CTFontCopyAttribute, CTFontCreateForString,
    kCTFontURLAttribute,
};
use crate::canvas::Canvas;
use crate::color::Color;
use crate::text::coretext::cached_raster::CachedRaster;
use crate::text::coretext::cf::apply_font_traits;
use crate::text::coretext::cf::cf_string;
use crate::text::coretext::cf::cf_string_to_rust;
use crate::text::coretext::cf::make_cg_color;
use crate::text::coretext::cf::utf8_range_to_utf16;
use crate::text::coretext::font_key::FontKey;
use crate::text::coretext::metrics_key::MetricsKey;
use crate::text::coretext::raster_key::RasterKey;
#[cfg(target_os = "macos")]
pub(crate) use crate::text::coretext::system_fallback_font::SystemFallbackFont;
use crate::text::{TextSize, TextStyle, draw_decoration, quotes};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
use std::ptr;
use tiny_skia::Pixmap;

/// 栅格缓存总像素字节上限（2 MB：在 64px Emoji 档下可缓存约 100 个 Emoji，避免滚屏清表抖动）。
pub(in crate::text::coretext) const MAX_RASTER_CACHE_BYTES: usize = 2 * 1024 * 1024;

/// 尺寸缓存上限。
pub(in crate::text::coretext) const MAX_METRICS_ENTRIES: usize = 512;

pub(crate) struct CoreTextBackend {
    color_space: CGColorSpaceRef,

    language: CFStringRef,

    locale: String,

    fonts: HashMap<FontKey, CTFontRef>,

    registered_families: HashSet<String>,

    metrics_cache: HashMap<MetricsKey, TextSize>,

    raster_cache: HashMap<RasterKey, CachedRaster>,

    raster_cache_bytes: usize,
}

impl CoreTextBackend {
    pub(crate) fn new(locale: &str) -> Self {
        let color_space = unsafe { CGColorSpaceCreateDeviceRGB() };
        let mapped = map_apple_language(locale);
        let language = cf_string(mapped);
        Self {
            color_space,
            language,
            locale: locale.to_owned(),
            fonts: HashMap::new(),
            registered_families: HashSet::new(),
            metrics_cache: HashMap::new(),
            raster_cache: HashMap::new(),
            raster_cache_bytes: 0,
        }
    }

    pub(crate) fn set_locale(&mut self, locale: &str) {
        if self.locale == locale {
            return;
        }
        self.locale = locale.to_owned();
        if !self.language.is_null() {
            unsafe { CFRelease(self.language) };
        }
        self.language = cf_string(map_apple_language(locale));
        self.release_fonts();
        self.clear_caches();
    }

    /// 内存吃紧时立刻清掉全部栅格与尺寸缓存（iOS `didReceiveMemoryWarning` 用）。
    pub(crate) fn clear_caches(&mut self) {
        self.metrics_cache.clear();
        self.metrics_cache.shrink_to_fit();
        self.raster_cache.clear();
        self.raster_cache.shrink_to_fit();
        self.raster_cache_bytes = 0;
    }

    /// 注册主题自带字体文件到当前进程，并记下它声明的字族名。
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub(crate) fn register_font_file(&mut self, path: &Path) -> bool {
        let Some(path_str) = path.to_str() else {
            return false;
        };
        let path_cf = cf_string(path_str);
        if path_cf.is_null() {
            return false;
        }
        let url = unsafe {
            CFURLCreateWithFileSystemPath(ptr::null(), path_cf, K_CF_URL_POSIX_PATH_STYLE, 0)
        };
        unsafe { CFRelease(path_cf) };
        if url.is_null() {
            return false;
        }
        let mut added = false;
        unsafe {
            let mut err = ptr::null_mut();
            let ok =
                CTFontManagerRegisterFontsForURL(url, K_CT_FONT_MANAGER_SCOPE_PROCESS, &mut err);
            if !err.is_null() {
                CFRelease(err);
            }
            if ok != 0 {
                added = true;
            }
            let descriptors = CTFontManagerCreateFontDescriptorsFromURL(url);
            if !descriptors.is_null() {
                let count = CFArrayGetCount(descriptors);
                for i in 0..count {
                    let desc = CFArrayGetValueAtIndex(descriptors, i) as CTFontDescriptorRef;
                    let fam = CTFontDescriptorCopyAttribute(desc, kCTFontFamilyNameAttribute)
                        as CFStringRef;
                    if !fam.is_null() {
                        if let Some(name) = cf_string_to_rust(fam) {
                            self.registered_families.insert(name);
                            added = true;
                        }
                        CFRelease(fam);
                    }
                }
                CFRelease(descriptors);
            }
            CFRelease(url);
        }
        if added {
            self.clear_caches();
        }
        added
    }

    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub(crate) fn has_family(&self, name: &str) -> bool {
        if self
            .registered_families
            .iter()
            .any(|f| f.eq_ignore_ascii_case(name))
        {
            return true;
        }
        let name_cf = cf_string(name);
        if name_cf.is_null() {
            return false;
        }
        let font = unsafe { CTFontCreateWithName(name_cf, 12.0, ptr::null()) };
        unsafe { CFRelease(name_cf) };
        if font.is_null() {
            return false;
        }
        let actual = unsafe { CTFontCopyFamilyName(font) };
        unsafe { CFRelease(font) };
        if actual.is_null() {
            return false;
        }
        let matched = cf_string_to_rust(actual).is_some_and(|fam| fam.eq_ignore_ascii_case(name));
        unsafe { CFRelease(actual) };
        matched
    }

    pub(crate) fn measure(
        &mut self,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
    ) -> TextSize {
        if text.is_empty() {
            return TextSize {
                width: 0.0,
                height: style.line_height,
                baseline: style.line_height * 0.8,
            };
        }
        let key = MetricsKey {
            text: text.to_owned(),
            family: family.map(str::to_owned),
            size_tenths: tenths(style.size),
            line_height_tenths: tenths(style.line_height),
            weight: style.weight.0,
            italic: style.italic,
        };
        if let Some(&cached) = self.metrics_cache.get(&key) {
            return cached;
        }

        let font = self.font_for(family, style.size, style.weight.0, style.italic);
        let line = self.create_line(text, font, Color::rgb(255, 255, 255), &[]);
        let size = if !line.is_null() {
            let mut ascent: CGFloat = 0.0;
            let mut descent: CGFloat = 0.0;
            let mut leading: CGFloat = 0.0;
            let width = unsafe {
                CTLineGetTypographicBounds(line, &mut ascent, &mut descent, &mut leading)
            };
            unsafe { CFRelease(line) };
            let baseline = compute_baseline(style.line_height, ascent as f32, descent as f32);
            TextSize {
                width: width.max(0.0) as f32,
                height: style.line_height,
                baseline,
            }
        } else {
            TextSize {
                width: 0.0,
                height: style.line_height,
                baseline: style.line_height * 0.8,
            }
        };

        if self.metrics_cache.len() >= MAX_METRICS_ENTRIES {
            self.metrics_cache.clear();
        }
        self.metrics_cache.insert(key, size);
        size
    }

    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub(crate) fn char_edges(
        &mut self,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
    ) -> Vec<f32> {
        if text.is_empty() {
            return vec![0.0];
        }
        let font = self.font_for(family, style.size, style.weight.0, style.italic);
        let line = self.create_line(text, font, Color::rgb(255, 255, 255), &[]);
        if line.is_null() {
            return vec![0.0; text.chars().count() + 1];
        }
        let mut edges = Vec::with_capacity(text.chars().count() + 1);
        edges.push(0.0);
        let mut utf16_index: CFIndex = 0;
        let mut prev = 0.0_f32;
        for ch in text.chars() {
            utf16_index += ch.len_utf16() as CFIndex;
            let offset =
                unsafe { CTLineGetOffsetForStringIndex(line, utf16_index, ptr::null_mut()) } as f32;
            let clamped = offset.max(prev);
            edges.push(clamped);
            prev = clamped;
        }
        unsafe { CFRelease(line) };
        edges
    }

    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
        spans: &[(Range<usize>, Color)],
        (x, y): (f32, f32),
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        if spans.is_empty() {
            return self.draw_plain(canvas, text, style, family, x, y);
        }
        let Some(raster) = self.rasterize_line(text, style, family, spans) else {
            return 0.0;
        };
        let baseline_y = y + compute_baseline(style.line_height, raster.ascent, raster.descent);
        let draw_x = (x - raster.pad_x).round() as i32;
        let draw_y = (baseline_y - raster.ascent - raster.pad_y).round() as i32;
        canvas.composite(draw_x, draw_y, &raster.pixmap);
        draw_decoration(canvas, style, x, Some((baseline_y, raster.advance)));
        raster.advance
    }

    pub(crate) fn trace_families(
        &mut self,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
    ) -> Vec<String> {
        let mut out = Vec::new();
        if text.is_empty() {
            return out;
        }
        let font = self.font_for(family, style.size, style.weight.0, style.italic);
        let line = self.create_line(text, font, Color::rgb(255, 255, 255), &[]);
        if line.is_null() {
            return out;
        }
        unsafe {
            let runs = CTLineGetGlyphRuns(line);
            if !runs.is_null() {
                let count = CFArrayGetCount(runs);
                for i in 0..count {
                    let run = CFArrayGetValueAtIndex(runs, i) as CTRunRef;
                    let attrs = CTRunGetAttributes(run);
                    if attrs.is_null() {
                        continue;
                    }
                    let run_font = CFDictionaryGetValue(attrs, kCTFontAttributeName) as CTFontRef;
                    if run_font.is_null() {
                        continue;
                    }
                    let fam_cf = CTFontCopyFamilyName(run_font);
                    if !fam_cf.is_null() {
                        if let Some(name) = cf_string_to_rust(fam_cf)
                            && out.last() != Some(&name)
                        {
                            out.push(name);
                        }
                        CFRelease(fam_cf);
                    }
                }
            }
            CFRelease(line);
        }
        out
    }

    /// 按指定基线位置绘制单字/字簇（供 macOS `cosmic-text` 缺字且 `swash` 无法栅格化的 `hvgl` 字体兜底），
    /// 复用光栅缓存，不画行下划线（由外层行绘制统一负责）。
    #[cfg(target_os = "macos")]
    pub(crate) fn draw_at_baseline(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
        x: f32,
        baseline_y: f32,
    ) {
        if text.is_empty() {
            return;
        }
        let Some(raster) = self.cached_plain_raster(text, style, family) else {
            return;
        };
        let draw_x = (x - raster.pad_x).round() as i32;
        let draw_y = (baseline_y - raster.ascent - raster.pad_y).round() as i32;
        canvas.composite(draw_x, draw_y, &raster.pixmap);
    }

    /// 问 macOS CoreText 级联回退：哪个系统/用户字体能画 `ch`；落到 `.LastResort` 说明系统也没有。
    #[cfg(target_os = "macos")]
    pub(crate) fn fallback_font_for_char(
        &mut self,
        ch: char,
        family: Option<&str>,
    ) -> Option<SystemFallbackFont> {
        let base = self.font_for(family, 16.0, 400, false);
        if base.is_null() {
            return None;
        }
        let mut utf8 = [0u8; 4];
        let text = ch.encode_utf8(&mut utf8);
        let text_cf = cf_string(text);
        if text_cf.is_null() {
            return None;
        }
        let range = CFRange {
            location: 0,
            length: ch.len_utf16() as CFIndex,
        };
        let resolved = unsafe { CTFontCreateForString(base, text_cf, range) };
        unsafe { CFRelease(text_cf) };
        if resolved.is_null() {
            return None;
        }
        let fam_cf = unsafe { CTFontCopyFamilyName(resolved) };
        let fam = if fam_cf.is_null() {
            None
        } else {
            let name = cf_string_to_rust(fam_cf);
            unsafe { CFRelease(fam_cf) };
            name
        };
        let Some(fam) = fam.filter(|name| name != ".LastResort" && name != "LastResort") else {
            unsafe { CFRelease(resolved) };
            return None;
        };
        let url_cf = unsafe { CTFontCopyAttribute(resolved, kCTFontURLAttribute) } as CFURLRef;
        let path = if url_cf.is_null() {
            None
        } else {
            let path_cf = unsafe { CFURLCopyFileSystemPath(url_cf, K_CF_URL_POSIX_PATH_STYLE) };
            unsafe { CFRelease(url_cf) };
            if path_cf.is_null() {
                None
            } else {
                let s = cf_string_to_rust(path_cf);
                unsafe { CFRelease(path_cf) };
                s.map(PathBuf::from)
            }
        };
        unsafe { CFRelease(resolved) };
        Some(SystemFallbackFont { family: fam, path })
    }

    fn cached_plain_raster(
        &mut self,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
    ) -> Option<&CachedRaster> {
        let key = RasterKey {
            text: text.to_owned(),
            family: family.map(str::to_owned),
            size_tenths: tenths(style.size),
            weight: style.weight.0,
            italic: style.italic,
            rgba: [style.color.r, style.color.g, style.color.b, style.color.a],
        };
        if !self.raster_cache.contains_key(&key) {
            let raster = self.rasterize_line(text, style, family, &[])?;
            let bytes = raster.pixmap.data().len();
            if self.raster_cache_bytes + bytes > MAX_RASTER_CACHE_BYTES {
                self.raster_cache.clear();
                self.raster_cache_bytes = 0;
            }
            self.raster_cache_bytes += bytes;
            self.raster_cache.insert(key.clone(), raster);
        }
        self.raster_cache.get(&key)
    }

    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    fn draw_plain(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
        x: f32,
        y: f32,
    ) -> f32 {
        let Some(raster) = self.cached_plain_raster(text, style, family) else {
            return 0.0;
        };
        let baseline_y = y + compute_baseline(style.line_height, raster.ascent, raster.descent);
        let draw_x = (x - raster.pad_x).round() as i32;
        let draw_y = (baseline_y - raster.ascent - raster.pad_y).round() as i32;
        let advance = raster.advance;
        canvas.composite(draw_x, draw_y, &raster.pixmap);
        draw_decoration(canvas, style, x, Some((baseline_y, advance)));
        advance
    }

    fn font_for(
        &mut self,
        family: Option<&str>,
        size_px: f32,
        weight: u16,
        italic: bool,
    ) -> CTFontRef {
        let key = FontKey {
            family: family.map(str::to_owned),
            size_tenths: tenths(size_px),
            weight,
            italic,
        };
        if let Some(&font) = self.fonts.get(&key) {
            return font;
        }
        let base = match family {
            Some(name) => {
                let name_cf = cf_string(name);
                let f = unsafe { CTFontCreateWithName(name_cf, size_px as CGFloat, ptr::null()) };
                unsafe { CFRelease(name_cf) };
                if f.is_null() {
                    unsafe {
                        CTFontCreateUIFontForLanguage(
                            K_CT_FONT_UI_FONT_SYSTEM,
                            size_px as CGFloat,
                            self.language,
                        )
                    }
                } else {
                    f
                }
            }
            None => unsafe {
                CTFontCreateUIFontForLanguage(
                    K_CT_FONT_UI_FONT_SYSTEM,
                    size_px as CGFloat,
                    self.language,
                )
            },
        };
        let font = if (weight != 400 || italic) && !base.is_null() {
            apply_font_traits(base, weight, italic).unwrap_or(base)
        } else {
            base
        };
        if !font.is_null() {
            self.fonts.insert(key, font);
        }
        font
    }

    fn create_line(
        &self,
        text: &str,
        font: CTFontRef,
        default_color: Color,
        spans: &[(Range<usize>, Color)],
    ) -> CTLineRef {
        if font.is_null() {
            return ptr::null();
        }
        unsafe {
            let text_cf = cf_string(text);
            let cg_color = make_cg_color(self.color_space, default_color);
            let keys = [
                kCTFontAttributeName as CFTypeRef,
                kCTForegroundColorAttributeName as CFTypeRef,
                kCTLanguageAttributeName as CFTypeRef,
            ];
            let vals = [
                font as CFTypeRef,
                cg_color as CFTypeRef,
                self.language as CFTypeRef,
            ];
            let attrs = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                3,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            );
            let base_attr = CFAttributedStringCreate(ptr::null(), text_cf, attrs);
            let quotes = quotes::han_quotes(text);
            let line = if spans.is_empty() && quotes.is_empty() || base_attr.is_null() {
                CTLineCreateWithAttributedString(base_attr)
            } else {
                let mutable = CFAttributedStringCreateMutableCopy(ptr::null(), 0, base_attr);
                if !mutable.is_null() {
                    if !quotes.is_empty() {
                        // 拿一个汉字按当前语言排一行，看它回退到哪张字体；字体归这一行所有，用完再释放
                        let sample = self.create_line("中", font, default_color, &[]);
                        if let Some(han) = first_run_font(sample) {
                            for range in &quotes {
                                if let Some(cf_range) = utf8_range_to_utf16(text, range) {
                                    CFAttributedStringSetAttribute(
                                        mutable,
                                        cf_range,
                                        kCTFontAttributeName,
                                        han as CFTypeRef,
                                    );
                                }
                            }
                        }
                        if !sample.is_null() {
                            CFRelease(sample);
                        }
                    }
                    for (range, color) in spans {
                        if let Some(cf_range) = utf8_range_to_utf16(text, range) {
                            let span_color = make_cg_color(self.color_space, *color);
                            CFAttributedStringSetAttribute(
                                mutable,
                                cf_range,
                                kCTForegroundColorAttributeName,
                                span_color as CFTypeRef,
                            );
                            if !span_color.is_null() {
                                CFRelease(span_color);
                            }
                        }
                    }
                    let l = CTLineCreateWithAttributedString(mutable.cast());
                    CFRelease(mutable.cast());
                    l
                } else {
                    CTLineCreateWithAttributedString(base_attr)
                }
            };
            if !base_attr.is_null() {
                CFRelease(base_attr);
            }
            if !attrs.is_null() {
                CFRelease(attrs);
            }
            if !cg_color.is_null() {
                CFRelease(cg_color);
            }
            if !text_cf.is_null() {
                CFRelease(text_cf);
            }
            line
        }
    }

    fn rasterize_line(
        &mut self,
        text: &str,
        style: &TextStyle,
        family: Option<&str>,
        spans: &[(Range<usize>, Color)],
    ) -> Option<CachedRaster> {
        let font = self.font_for(family, style.size, style.weight.0, style.italic);
        let line = self.create_line(text, font, style.color, spans);
        if line.is_null() {
            return None;
        }
        let mut ascent: CGFloat = 0.0;
        let mut descent: CGFloat = 0.0;
        let mut leading: CGFloat = 0.0;
        let width_f =
            unsafe { CTLineGetTypographicBounds(line, &mut ascent, &mut descent, &mut leading) };

        let pad_x = 4.0_f32;
        let pad_y = 4.0_f32;
        let w = (width_f.ceil() as u32 + (pad_x * 2.0) as u32).clamp(1, 2048);
        let h = ((ascent + descent).ceil() as u32 + (pad_y * 2.0) as u32).clamp(1, 512);
        let Some(mut pixmap) = Pixmap::new(w, h) else {
            unsafe { CFRelease(line) };
            return None;
        };

        // SAFETY: 缓冲区是 `pixmap` 的 w × h × 4 字节，行宽按 4 字节一像素给足；上下文在本函数内释放，不比 `pixmap` 活得久。
        let ctx = unsafe {
            CGBitmapContextCreate(
                pixmap.data_mut().as_mut_ptr().cast(),
                w as usize,
                h as usize,
                8,
                (w * 4) as usize,
                self.color_space,
                K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST | K_CG_BITMAP_BYTE_ORDER_32_BIG,
            )
        };
        if !ctx.is_null() {
            unsafe {
                CGContextSetAllowsAntialiasing(ctx, true);
                CGContextSetShouldAntialias(ctx, true);
                CGContextSetAllowsFontSmoothing(ctx, true);
                CGContextSetShouldSmoothFonts(ctx, true);
                CGContextSetAllowsFontSubpixelPositioning(ctx, true);
                CGContextSetShouldSubpixelPositionFonts(ctx, true);
                // CGBitmapContext 原点在左下、y 向上；基线放 descent + pad_y 即正向落进位图。
                CGContextSetTextPosition(ctx, pad_x as CGFloat, descent + pad_y as CGFloat);
                CTLineDraw(line, ctx);
                CGContextRelease(ctx);
            }
        }
        unsafe { CFRelease(line) };

        // 确保通道不大于 alpha（守住 tiny-skia 预乘不变量）。
        for px in pixmap.data_mut().as_chunks_mut::<4>().0 {
            let a = px[3];
            px[0] = px[0].min(a);
            px[1] = px[1].min(a);
            px[2] = px[2].min(a);
        }

        Some(CachedRaster {
            pad_x,
            pad_y,
            ascent: ascent as f32,
            descent: descent.max(0.0) as f32,
            advance: width_f.max(0.0) as f32,
            pixmap,
        })
    }

    fn release_fonts(&mut self) {
        for &font in self.fonts.values() {
            if !font.is_null() {
                unsafe { CFRelease(font) };
            }
        }
        self.fonts.clear();
    }
}

// SAFETY: 持有的 CGColorSpaceRef / CFStringRef / CTFontRef 都是不可变对象，CoreFoundation 允许跨线程使用；
// 后端独占这些引用，不与别处共享可变状态。
unsafe impl Send for CoreTextBackend {}

impl Drop for CoreTextBackend {
    fn drop(&mut self) {
        self.release_fonts();
        if !self.language.is_null() {
            unsafe { CFRelease(self.language) };
        }
        if !self.color_space.is_null() {
            unsafe { CGColorSpaceRelease(self.color_space) };
        }
    }
}

/// 一行里第一段字形用的字体（借用，随 `line` 释放）。
fn first_run_font(line: CTLineRef) -> Option<CTFontRef> {
    if line.is_null() {
        return None;
    }
    unsafe {
        let runs = CTLineGetGlyphRuns(line);
        if runs.is_null() || CFArrayGetCount(runs) == 0 {
            return None;
        }
        let attrs = CTRunGetAttributes(CFArrayGetValueAtIndex(runs, 0) as CTRunRef);
        if attrs.is_null() {
            return None;
        }
        let font = CFDictionaryGetValue(attrs, kCTFontAttributeName) as CTFontRef;
        (!font.is_null()).then_some(font)
    }
}

pub(in crate::text::coretext) fn map_apple_language(locale: &str) -> &'static str {
    match locale {
        l if l.starts_with("zh-TW") => "zh-Hant-TW",
        l if l.starts_with("zh-HK") => "zh-Hant-HK",
        l if l.starts_with("zh-MO") => "zh-Hant-MO",
        l if l.starts_with("ja") => "ja",
        l if l.starts_with("ko") => "ko",
        _ => "zh-Hans",
    }
}

pub(in crate::text::coretext) fn tenths(value: f32) -> u32 {
    (value.max(1.0) * 10.0).round() as u32
}

pub(in crate::text::coretext) fn compute_baseline(
    line_height: f32,
    ascent: f32,
    descent: f32,
) -> f32 {
    let text_h = ascent + descent;
    ((line_height - text_h) * 0.5 + ascent).round()
}
