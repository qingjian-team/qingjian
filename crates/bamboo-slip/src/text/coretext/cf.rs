//! CoreFoundation 与 CoreGraphics 的小工具：字符串、颜色、字体特征与 UTF-16 区间换算。
//! 引用的所有权约定见 `mod.rs` 文件头。

use crate::color::Color;
use crate::text::coretext::sys;
use crate::text::coretext::sys::{
    CFArrayGetCount, CFArrayGetValueAtIndex, CFDictionaryCreate, CFDictionaryGetValue, CFIndex,
    CFNumberCreate, CFNumberGetValue, CFRange, CFRelease, CFStringCreateWithBytes,
    CFStringGetCString, CFStringGetLength, CFStringRef, CFTypeRef, CGColorCreate, CGColorSpaceRef,
    CGFloat, CTFontCopyVariationAxes, CTFontCreateCopyWithAttributes,
    CTFontDescriptorCreateWithAttributes, CTFontRef, K_CF_NUMBER_FLOAT64_TYPE,
    K_CF_NUMBER_SINT32_TYPE, K_CF_NUMBER_UINT32_TYPE, K_CF_STRING_ENCODING_UTF8,
    K_CT_FONT_TRAIT_ITALIC, kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks,
    kCTFontSymbolicTrait, kCTFontTraitsAttribute, kCTFontVariationAttribute,
    kCTFontVariationAxisIdentifierKey, kCTFontVariationAxisMaximumValueKey,
    kCTFontVariationAxisMinimumValueKey, kCTFontWeightTrait,
};
use std::ops::Range;
use std::ptr;

pub(in crate::text::coretext) fn utf8_range_to_utf16(
    text: &str,
    range: &Range<usize>,
) -> Option<CFRange> {
    if range.start >= range.end || range.end > text.len() {
        return None;
    }
    let prefix = text.get(..range.start)?;
    let slice = text.get(range.start..range.end)?;
    let location = prefix.encode_utf16().count() as CFIndex;
    let length = slice.encode_utf16().count() as CFIndex;
    Some(CFRange { location, length })
}

pub(in crate::text::coretext) fn make_cg_color(
    space: CGColorSpaceRef,
    color: Color,
) -> sys::CGColorRef {
    let comps: [CGFloat; 4] = [
        color.r as CGFloat / 255.0,
        color.g as CGFloat / 255.0,
        color.b as CGFloat / 255.0,
        color.a as CGFloat / 255.0,
    ];
    unsafe { CGColorCreate(space, comps.as_ptr()) }
}

/// OpenType 可变字重轴标识 `'wght'`。
const WGHT_AXIS_TAG: u32 = u32::from_be_bytes(*b"wght");

/// CSS 字重（100–900）到 Apple `kCTFontWeightTrait`（-0.8..0.62）的分段线性映射：
/// 整百点与 Apple 档位对齐，中间值（如 450）线性插值，静态字体仍由 CoreText 吸附到最近字重。
fn trait_weight(weight: u16) -> CGFloat {
    const KNOTS: [(f64, f64); 9] = [
        (100.0, -0.8),
        (200.0, -0.6),
        (300.0, -0.4),
        (400.0, 0.0),
        (500.0, 0.23),
        (600.0, 0.30),
        (700.0, 0.40),
        (800.0, 0.56),
        (900.0, 0.62),
    ];
    let w = f64::from(weight).clamp(100.0, 900.0);
    for pair in KNOTS.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if w <= x1 {
            let t = (w - x0) / (x1 - x0);
            return y0 + (y1 - y0) * t;
        }
    }
    KNOTS[KNOTS.len() - 1].1
}

/// 字体带有 OpenType `wght` 可变轴时返回其 `[min, max]` 范围（如苹方 `100..=600`、系统字 `1..=1000`）。
fn wght_axis_range(font: CTFontRef) -> Option<(f64, f64)> {
    unsafe {
        let axes = CTFontCopyVariationAxes(font);
        if axes.is_null() {
            return None;
        }
        let mut found = None;
        let count = CFArrayGetCount(axes);
        for index in 0..count {
            let dict = CFArrayGetValueAtIndex(axes, index);
            if dict.is_null() {
                continue;
            }
            let id_ref = CFDictionaryGetValue(dict, kCTFontVariationAxisIdentifierKey as CFTypeRef);
            if id_ref.is_null() {
                continue;
            }
            let mut id = 0_i32;
            if CFNumberGetValue(id_ref, K_CF_NUMBER_SINT32_TYPE, (&raw mut id).cast()) == 0 {
                continue;
            }
            if id as u32 != WGHT_AXIS_TAG {
                continue;
            }
            let min_ref =
                CFDictionaryGetValue(dict, kCTFontVariationAxisMinimumValueKey as CFTypeRef);
            let max_ref =
                CFDictionaryGetValue(dict, kCTFontVariationAxisMaximumValueKey as CFTypeRef);
            let (mut min, mut max) = (0.0_f64, 0.0_f64);
            if !min_ref.is_null()
                && !max_ref.is_null()
                && CFNumberGetValue(min_ref, K_CF_NUMBER_FLOAT64_TYPE, (&raw mut min).cast()) != 0
                && CFNumberGetValue(max_ref, K_CF_NUMBER_FLOAT64_TYPE, (&raw mut max).cast()) != 0
            {
                found = Some((min, max));
            }
            break;
        }
        CFRelease(axes);
        found
    }
}

pub(in crate::text::coretext) fn apply_font_traits(
    base: CTFontRef,
    weight: u16,
    italic: bool,
) -> Option<CTFontRef> {
    let wght_range = (weight != 400).then(|| wght_axis_range(base)).flatten();
    let trait_w = trait_weight(weight);
    unsafe {
        let mut a_keys: Vec<CFTypeRef> = Vec::with_capacity(2);
        let mut a_vals: Vec<CFTypeRef> = Vec::with_capacity(2);
        let mut owned: Vec<CFTypeRef> = Vec::with_capacity(6);

        // 带 `wght` 轴的可变字体（苹方、系统字等）直接写可变轴坐标，才能在 450 这类中间字重上连续生效
        if let Some((min, max)) = wght_range {
            let tag = WGHT_AXIS_TAG as i32;
            let coord = f64::from(weight).clamp(min, max);
            let tag_num = CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_SINT32_TYPE,
                (&raw const tag).cast(),
            );
            let val_num = CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_FLOAT64_TYPE,
                (&raw const coord).cast(),
            );
            let v_keys = [tag_num as CFTypeRef];
            let v_vals = [val_num as CFTypeRef];
            let var_dict = CFDictionaryCreate(
                ptr::null(),
                v_keys.as_ptr(),
                v_vals.as_ptr(),
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            );
            a_keys.push(kCTFontVariationAttribute as CFTypeRef);
            a_vals.push(var_dict as CFTypeRef);
            owned.extend([
                tag_num as CFTypeRef,
                val_num as CFTypeRef,
                var_dict as CFTypeRef,
            ]);
        }

        let mut t_keys: Vec<CFTypeRef> = Vec::with_capacity(2);
        let mut t_vals: Vec<CFTypeRef> = Vec::with_capacity(2);
        if weight != 400 && wght_range.is_none() {
            let num = CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_FLOAT64_TYPE,
                (&raw const trait_w).cast(),
            );
            t_keys.push(kCTFontWeightTrait as CFTypeRef);
            t_vals.push(num as CFTypeRef);
            owned.push(num as CFTypeRef);
        }
        if italic {
            let sym: u32 = K_CT_FONT_TRAIT_ITALIC;
            let num = CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_UINT32_TYPE,
                (&raw const sym).cast(),
            );
            t_keys.push(kCTFontSymbolicTrait as CFTypeRef);
            t_vals.push(num as CFTypeRef);
            owned.push(num as CFTypeRef);
        }
        if !t_keys.is_empty() {
            let traits_dict = CFDictionaryCreate(
                ptr::null(),
                t_keys.as_ptr(),
                t_vals.as_ptr(),
                t_keys.len() as CFIndex,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            );
            a_keys.push(kCTFontTraitsAttribute as CFTypeRef);
            a_vals.push(traits_dict as CFTypeRef);
            owned.push(traits_dict as CFTypeRef);
        }
        let attrs_dict = CFDictionaryCreate(
            ptr::null(),
            a_keys.as_ptr(),
            a_vals.as_ptr(),
            a_keys.len() as CFIndex,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        let desc = CTFontDescriptorCreateWithAttributes(attrs_dict);
        let copy = CTFontCreateCopyWithAttributes(base, 0.0, ptr::null(), desc);
        if !desc.is_null() {
            CFRelease(desc);
        }
        if !attrs_dict.is_null() {
            CFRelease(attrs_dict);
        }
        for obj in owned {
            if !obj.is_null() {
                CFRelease(obj);
            }
        }
        if copy.is_null() {
            None
        } else {
            CFRelease(base);
            Some(copy)
        }
    }
}

pub(in crate::text::coretext) fn cf_string(s: &str) -> CFStringRef {
    unsafe {
        CFStringCreateWithBytes(
            ptr::null(),
            s.as_ptr(),
            s.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    }
}

pub(in crate::text::coretext) fn cf_string_to_rust(cf: CFStringRef) -> Option<String> {
    let utf16_len = unsafe { CFStringGetLength(cf) };
    if utf16_len < 0 {
        return None;
    }
    let cap = (utf16_len as usize)
        .saturating_mul(4)
        .saturating_add(1)
        .max(256);
    let mut buf = vec![0u8; cap];
    let ok = unsafe {
        CFStringGetCString(
            cf,
            buf.as_mut_ptr(),
            buf.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8(buf[..len].to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::trait_weight;

    #[test]
    fn trait_weight_interpolates_intermediate_weights() {
        assert!((trait_weight(400) - 0.0).abs() < 1e-9);
        assert!((trait_weight(450) - 0.115).abs() < 1e-9);
        assert!((trait_weight(500) - 0.23).abs() < 1e-9);
        assert!((trait_weight(700) - 0.40).abs() < 1e-9);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn coretext_and_cosmic_render_450_between_400_and_500_for_variable_fonts() {
        use crate::canvas::Canvas;
        use crate::color::Color;
        use crate::text::coretext::CoreTextBackend;
        use crate::text::font::{FontSpec, FontWeight};
        use crate::text::{FontLibrary, TextPainter, TextStyle};

        // 1) CoreText 后端：系统可变 PingFangUI.ttc 在 450 上严格介于 400 与 500 之间
        let mut ct = CoreTextBackend::new("zh-Hans");
        let ct_ink = |ct: &mut CoreTextBackend, weight: u16| -> u64 {
            let style = TextStyle::new(
                FontSpec {
                    size: 32.0,
                    line_height: 40.0,
                    weight: FontWeight(weight),
                    italic: false,
                    family: Default::default(),
                },
                1.0,
                Color::rgb(0, 0, 0),
                1.0,
            );
            let mut canvas = Canvas::new(160, 64).unwrap();
            ct.draw(
                &mut canvas,
                "青简输入法",
                &style,
                Some("PingFang SC"),
                &[],
                (8.0, 8.0),
            );
            canvas
                .pixmap()
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| u64::from(px[3]))
                .sum()
        };
        let (ct400, ct450, ct500) = (
            ct_ink(&mut ct, 400),
            ct_ink(&mut ct, 450),
            ct_ink(&mut ct, 500),
        );
        assert!(
            ct400 < ct450 && ct450 < ct500,
            "expected CoreText PingFang SC ink(400) < ink(450) < ink(500), got {ct400}, {ct450}, {ct500}"
        );

        // 2) cosmic-text 后端：可变字体 SFNS.ttf（系统英文字体）在 450 上严格介于 400 与 500 之间
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        let painter_ink = |painter: &mut TextPainter, weight: u16| -> u64 {
            let style = TextStyle::new(
                FontSpec {
                    size: 32.0,
                    line_height: 40.0,
                    weight: FontWeight(weight),
                    italic: false,
                    family: Default::default(),
                },
                1.0,
                Color::rgb(0, 0, 0),
                1.0,
            );
            let mut canvas = Canvas::new(160, 64).unwrap();
            painter.draw(&mut canvas, "Qingjian", &style, 8.0, 8.0);
            canvas
                .pixmap()
                .data()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| u64::from(px[3]))
                .sum()
        };
        let (w400, w450, w500) = (
            painter_ink(&mut painter, 400),
            painter_ink(&mut painter, 450),
            painter_ink(&mut painter, 500),
        );
        assert!(
            w400 < w450 && w450 < w500,
            "expected SFNS.ttf ink(400) < ink(450) < ink(500), got {w400}, {w450}, {w500}"
        );
    }
}
