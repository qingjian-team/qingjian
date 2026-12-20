//! CoreFoundation 与 CoreGraphics 的小工具：字符串、颜色、字体特征与 UTF-16 区间换算。
//! 引用的所有权约定见 `mod.rs` 文件头。

use crate::color::Color;
use crate::text::coretext::sys;
use crate::text::coretext::sys::{
    CFDictionaryCreate, CFIndex, CFNumberCreate, CFRange, CFRelease, CFStringCreateWithBytes,
    CFStringGetCString, CFStringGetLength, CFStringRef, CFTypeRef, CGColorCreate, CGColorSpaceRef,
    CGFloat, CTFontCreateCopyWithAttributes, CTFontDescriptorCreateWithAttributes, CTFontRef,
    K_CF_NUMBER_FLOAT64_TYPE, K_CF_NUMBER_UINT32_TYPE, K_CF_STRING_ENCODING_UTF8,
    K_CT_FONT_TRAIT_ITALIC, kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks,
    kCTFontSymbolicTrait, kCTFontTraitsAttribute, kCTFontWeightTrait,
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

pub(in crate::text::coretext) fn apply_font_traits(
    base: CTFontRef,
    weight: u16,
    italic: bool,
) -> Option<CTFontRef> {
    let trait_weight: CGFloat = match weight {
        0..=150 => -0.8,
        151..=250 => -0.6,
        251..=350 => -0.4,
        351..=450 => 0.0,
        451..=550 => 0.23,
        551..=650 => 0.30,
        651..=750 => 0.40,
        751..=850 => 0.56,
        _ => 0.62,
    };
    unsafe {
        let mut t_keys: Vec<CFTypeRef> = Vec::with_capacity(2);
        let mut t_vals: Vec<CFTypeRef> = Vec::with_capacity(2);
        let mut owned: Vec<CFTypeRef> = Vec::with_capacity(2);

        if weight != 400 {
            let num = CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_FLOAT64_TYPE,
                (&raw const trait_weight).cast(),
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
        let traits_dict = CFDictionaryCreate(
            ptr::null(),
            t_keys.as_ptr(),
            t_vals.as_ptr(),
            t_keys.len() as CFIndex,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        let a_keys = [kCTFontTraitsAttribute as CFTypeRef];
        let a_vals = [traits_dict as CFTypeRef];
        let attrs_dict = CFDictionaryCreate(
            ptr::null(),
            a_keys.as_ptr(),
            a_vals.as_ptr(),
            1,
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
        if !traits_dict.is_null() {
            CFRelease(traits_dict);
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
