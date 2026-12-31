//! Apple CoreFoundation / CoreText / CoreGraphics 的最小 C FFI 声明（供 CoreText 文字后端使用）。

use std::ffi::c_void;

pub(super) type CFTypeRef = *const c_void;
pub(super) type CFAllocatorRef = *const c_void;
pub(super) type CFStringRef = *const c_void;
pub(super) type CFURLRef = *const c_void;
pub(super) type CFDictionaryRef = *const c_void;
pub(super) type CFAttributedStringRef = *const c_void;
pub(super) type CFMutableAttributedStringRef = *mut c_void;
pub(super) type CFArrayRef = *const c_void;
pub(super) type CFNumberRef = *const c_void;
pub(super) type CFErrorRef = *mut c_void;
pub(super) type CFIndex = isize;
pub(super) type CFStringEncoding = u32;

pub(super) type CTFontRef = *const c_void;
pub(super) type CTFontDescriptorRef = *const c_void;
pub(super) type CTLineRef = *const c_void;
pub(super) type CTRunRef = *const c_void;

pub(super) type CGColorSpaceRef = *const c_void;
pub(super) type CGColorRef = *const c_void;
pub(super) type CGContextRef = *const c_void;
pub(super) type CGFloat = f64;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct CFRange {
    pub location: CFIndex,

    pub length: CFIndex,
}

pub(super) const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;
pub(super) const K_CF_URL_POSIX_PATH_STYLE: CFIndex = 0;
pub(super) const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
pub(super) const K_CF_NUMBER_FLOAT64_TYPE: i32 = 6;
pub(super) const K_CF_NUMBER_UINT32_TYPE: i32 = 15;
pub(super) const K_CT_FONT_UI_FONT_SYSTEM: u32 = 2;
pub(super) const K_CT_FONT_TRAIT_ITALIC: u32 = 1 << 0;
pub(super) const K_CT_FONT_MANAGER_SCOPE_PROCESS: u32 = 1;
pub(super) const K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST: u32 = 1;
pub(super) const K_CG_BITMAP_BYTE_ORDER_32_BIG: u32 = 4 << 12;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCFTypeDictionaryKeyCallBacks: c_void;
    pub(super) static kCFTypeDictionaryValueCallBacks: c_void;

    pub(super) fn CFRelease(cf: CFTypeRef);
    pub(super) fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: CFIndex,
        encoding: CFStringEncoding,
        is_external_representation: u8,
    ) -> CFStringRef;
    pub(super) fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    pub(super) fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut u8,
        buffer_size: CFIndex,
        encoding: CFStringEncoding,
    ) -> u8;
    pub(super) fn CFURLCreateWithFileSystemPath(
        allocator: CFAllocatorRef,
        file_path: CFStringRef,
        path_style: CFIndex,
        is_directory: u8,
    ) -> CFURLRef;
    #[cfg(target_os = "macos")]
    pub(super) fn CFURLCopyFileSystemPath(an_url: CFURLRef, path_style: CFIndex) -> CFStringRef;
    pub(super) fn CFNumberCreate(
        allocator: CFAllocatorRef,
        the_type: i32,
        value_ptr: *const c_void,
    ) -> CFNumberRef;
    pub(super) fn CFNumberGetValue(
        number: CFNumberRef,
        the_type: i32,
        value_ptr: *mut c_void,
    ) -> u8;
    pub(super) fn CFDictionaryCreate(
        allocator: CFAllocatorRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        num_values: CFIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFDictionaryRef;
    pub(super) fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    pub(super) fn CFAttributedStringCreate(
        alloc: CFAllocatorRef,
        string: CFStringRef,
        attributes: CFDictionaryRef,
    ) -> CFAttributedStringRef;
    pub(super) fn CFAttributedStringCreateMutableCopy(
        alloc: CFAllocatorRef,
        max_length: CFIndex,
        a_str: CFAttributedStringRef,
    ) -> CFMutableAttributedStringRef;
    pub(super) fn CFAttributedStringSetAttribute(
        a_str: CFMutableAttributedStringRef,
        range: CFRange,
        attr_name: CFStringRef,
        value: CFTypeRef,
    );
    pub(super) fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    pub(super) fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> CFTypeRef;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCTFontAttributeName: CFStringRef;
    pub(super) static kCTForegroundColorAttributeName: CFStringRef;
    pub(super) static kCTLanguageAttributeName: CFStringRef;
    pub(super) static kCTFontTraitsAttribute: CFStringRef;
    pub(super) static kCTFontWeightTrait: CFStringRef;
    pub(super) static kCTFontSymbolicTrait: CFStringRef;
    pub(super) static kCTFontVariationAttribute: CFStringRef;
    pub(super) static kCTFontVariationAxisIdentifierKey: CFStringRef;
    pub(super) static kCTFontVariationAxisMinimumValueKey: CFStringRef;
    pub(super) static kCTFontVariationAxisMaximumValueKey: CFStringRef;
    pub(super) static kCTFontFamilyNameAttribute: CFStringRef;
    #[cfg(target_os = "macos")]
    pub(super) static kCTFontURLAttribute: CFStringRef;

    pub(super) fn CTFontCreateUIFontForLanguage(
        ui_type: u32,
        size: CGFloat,
        language: CFStringRef,
    ) -> CTFontRef;
    pub(super) fn CTFontCreateWithName(
        name: CFStringRef,
        size: CGFloat,
        matrix: *const c_void,
    ) -> CTFontRef;
    #[cfg(target_os = "macos")]
    pub(super) fn CTFontCreateForString(
        current_font: CTFontRef,
        string: CFStringRef,
        range: CFRange,
    ) -> CTFontRef;
    #[cfg(target_os = "macos")]
    pub(super) fn CTFontCopyAttribute(font: CTFontRef, attribute: CFStringRef) -> CFTypeRef;
    pub(super) fn CTFontCreateCopyWithAttributes(
        font: CTFontRef,
        size: CGFloat,
        matrix: *const c_void,
        attributes: CTFontDescriptorRef,
    ) -> CTFontRef;
    pub(super) fn CTFontDescriptorCreateWithAttributes(
        attributes: CFDictionaryRef,
    ) -> CTFontDescriptorRef;
    pub(super) fn CTFontDescriptorCopyAttribute(
        descriptor: CTFontDescriptorRef,
        attribute: CFStringRef,
    ) -> CFTypeRef;
    pub(super) fn CTFontCopyFamilyName(font: CTFontRef) -> CFStringRef;
    pub(super) fn CTFontCopyVariationAxes(font: CTFontRef) -> CFArrayRef;
    pub(super) fn CTFontManagerRegisterFontsForURL(
        font_url: CFURLRef,
        scope: u32,
        error: *mut CFErrorRef,
    ) -> u8;
    pub(super) fn CTFontManagerCreateFontDescriptorsFromURL(file_url: CFURLRef) -> CFArrayRef;
    pub(super) fn CTLineCreateWithAttributedString(attr_string: CFAttributedStringRef)
    -> CTLineRef;
    pub(super) fn CTLineGetTypographicBounds(
        line: CTLineRef,
        ascent: *mut CGFloat,
        descent: *mut CGFloat,
        leading: *mut CGFloat,
    ) -> CGFloat;
    pub(super) fn CTLineGetOffsetForStringIndex(
        line: CTLineRef,
        char_index: CFIndex,
        secondary_offset: *mut CGFloat,
    ) -> CGFloat;
    pub(super) fn CTLineDraw(line: CTLineRef, context: CGContextRef);
    pub(super) fn CTLineGetGlyphRuns(line: CTLineRef) -> CFArrayRef;
    pub(super) fn CTRunGetAttributes(run: CTRunRef) -> CFDictionaryRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    pub(super) fn CGColorSpaceRelease(space: CGColorSpaceRef);
    pub(super) fn CGColorCreate(space: CGColorSpaceRef, components: *const CGFloat) -> CGColorRef;
    pub(super) fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
    ) -> CGContextRef;
    pub(super) fn CGContextRelease(c: CGContextRef);
    pub(super) fn CGContextSetAllowsAntialiasing(c: CGContextRef, allows: bool);
    pub(super) fn CGContextSetShouldAntialias(c: CGContextRef, should: bool);
    pub(super) fn CGContextSetAllowsFontSmoothing(c: CGContextRef, allows: bool);
    pub(super) fn CGContextSetShouldSmoothFonts(c: CGContextRef, should: bool);
    pub(super) fn CGContextSetAllowsFontSubpixelPositioning(c: CGContextRef, allows: bool);
    pub(super) fn CGContextSetShouldSubpixelPositionFonts(c: CGContextRef, should: bool);
    pub(super) fn CGContextSetTextPosition(c: CGContextRef, x: CGFloat, y: CGFloat);
}
