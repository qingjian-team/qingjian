//! 剪贴板图片低内存降采样解码与有界 LRU 缓存。
//! - Apple 平台直接走系统 `ImageIO` 流式降采样，避免 12MP 原图全量解压突破 iOS 48 MB 内存红线；
//! - 非 Apple 平台走纯 Rust `image` 解码后立即缩放并释放原图，只保留降采样后的预乘 RGBA8 `Pixmap`。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use bamboo_slip::Pixmap;
#[cfg(not(target_vendor = "apple"))]
use bamboo_slip::tiny_skia::PremultipliedColorU8;

/// 缩略图缓存最多保留条数。
const MAX_THUMB_ENTRIES: usize = 16;

/// 缩略图缓存总像素字节上限（2 MB，保证 iOS 键盘扩展下有充裕安全边际）。
const MAX_THUMB_BYTES: usize = 2 * 1024 * 1024;

/// 解码失败路径的负缓存上限，避免每帧反复读盘。
const MAX_FAILED_PATHS: usize = 32;

/// 全屏图片预览长边解码上限（iOS 偏保守守内存红线，Android 放宽到 960px）。
#[cfg(target_os = "ios")]
pub const MAX_PREVIEW_PIXEL_SIZE: u32 = 720;
#[cfg(not(target_os = "ios"))]
pub const MAX_PREVIEW_PIXEL_SIZE: u32 = 960;

struct ThumbEntry {
    pixmap: Pixmap,
    bytes: usize,
    last_used: u64,
}

#[derive(Default)]
pub struct ImageCache {
    thumbs: HashMap<(String, u32), ThumbEntry>,
    thumb_bytes: usize,
    failed: HashSet<String>,
    clock: u64,

    /// 当前预览图 `(路径, 解码长边, 位图)`；位图为 `None` 表示解码失败，不再重试。
    preview: Option<(String, u32, Option<Pixmap>)>,
}

impl ImageCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 获取并缓存剪贴板列表缩略图；`target_px` 会按 64px 分桶避免微小抖动导致重复解码。
    pub fn get_thumbnail(&mut self, path: &str, target_px: u32) -> Option<&Pixmap> {
        if path.is_empty() || self.failed.contains(path) {
            return None;
        }
        let bucket = bucket_size(target_px.clamp(64, 512));
        let key = (path.to_owned(), bucket);
        if self.thumbs.contains_key(&key) {
            self.clock = self.clock.wrapping_add(1);
            if let Some(entry) = self.thumbs.get_mut(&key) {
                entry.last_used = self.clock;
            }
            return self.thumbs.get(&key).map(|e| &e.pixmap);
        }

        let Some(pixmap) = decode_downsampled(Path::new(path), bucket) else {
            self.mark_failed(path);
            return None;
        };
        let bytes = pixmap.data().len();
        if bytes > MAX_THUMB_BYTES {
            return None;
        }
        self.evict_for(bytes);
        self.clock = self.clock.wrapping_add(1);
        self.thumb_bytes += bytes;
        self.thumbs.insert(
            key.clone(),
            ThumbEntry {
                pixmap,
                bytes,
                last_used: self.clock,
            },
        );
        self.thumbs.get(&key).map(|e| &e.pixmap)
    }

    /// 获取并缓存当前唯一一张全屏预览图（切换路径或关闭预览时立即释放旧图）。
    pub fn get_preview(&mut self, path: &str, max_px: u32) -> Option<&Pixmap> {
        if path.is_empty() {
            return None;
        }
        let target = max_px.clamp(128, MAX_PREVIEW_PIXEL_SIZE);
        if let Some((cached_path, cached_px, _)) = &self.preview
            && cached_path == path
            && *cached_px == target
        {
            return self.preview.as_ref().and_then(|(_, _, p)| p.as_ref());
        }
        // 先放掉旧图再解码，两张大图不同时占内存
        self.preview = None;
        let pixmap = decode_downsampled(Path::new(path), target);
        self.preview = Some((path.to_owned(), target, pixmap));
        self.preview.as_ref().and_then(|(_, _, p)| p.as_ref())
    }

    /// 仅释放全屏预览图（预览关闭时立即归还内存）。
    pub fn clear_preview(&mut self) {
        self.preview = None;
    }

    /// 仅释放缩略图缓存（切离剪贴板面板时归还内存）。
    pub fn clear_thumbnails(&mut self) {
        self.thumbs.clear();
        self.thumb_bytes = 0;
        self.failed.clear();
    }

    /// 释放所有图片缓存（内存警告 / 会话重置）。
    pub fn clear(&mut self) {
        self.clear_preview();
        self.clear_thumbnails();
    }

    /// 当前已缓存缩略图张数（用于单测与内存观测）。
    pub fn thumbnail_count(&self) -> usize {
        self.thumbs.len()
    }

    /// 当前已缓存缩略图占用像素字节数（用于单测与内存观测）。
    pub fn thumbnail_bytes(&self) -> usize {
        self.thumb_bytes
    }

    /// 当前是否持有全屏预览图缓冲。
    pub fn has_preview_pixmap(&self) -> bool {
        self.preview.is_some()
    }

    fn mark_failed(&mut self, path: &str) {
        if self.failed.len() >= MAX_FAILED_PATHS {
            self.failed.clear();
        }
        self.failed.insert(path.to_owned());
    }

    fn evict_for(&mut self, incoming_bytes: usize) {
        while !self.thumbs.is_empty()
            && (self.thumbs.len() >= MAX_THUMB_ENTRIES
                || self.thumb_bytes + incoming_bytes > MAX_THUMB_BYTES)
        {
            let oldest = self
                .thumbs
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone());
            let Some(key) = oldest else {
                break;
            };
            if let Some(removed) = self.thumbs.remove(&key) {
                self.thumb_bytes = self.thumb_bytes.saturating_sub(removed.bytes);
            }
        }
    }
}

fn bucket_size(px: u32) -> u32 {
    px.div_ceil(64) * 64
}

/// 预乘直通 RGBA8 像素写入 `Pixmap`（用于软件解码后端）。
#[cfg(not(target_vendor = "apple"))]
fn rgba8_to_pixmap(width: u32, height: u32, rgba: &[u8]) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    let dst = pixmap.pixels_mut();
    for (out, chunk) in dst.iter_mut().zip(rgba.as_chunks::<4>().0) {
        let a = chunk[3];
        let (r, g, b) = if a == 255 {
            (chunk[0], chunk[1], chunk[2])
        } else if a == 0 {
            (0, 0, 0)
        } else {
            let mul = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            (mul(chunk[0]), mul(chunk[1]), mul(chunk[2]))
        };
        if let Some(px) = PremultipliedColorU8::from_rgba(r, g, b, a) {
            *out = px;
        }
    }
    Some(pixmap)
}

#[cfg(not(target_vendor = "apple"))]
fn decode_downsampled(path: &Path, max_px: u32) -> Option<Pixmap> {
    // 按内容认格式：记剪贴板时认不出的类型一律存成 .png，扩展名不可靠
    let img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let resized = if w.max(h) > max_px {
        img.thumbnail(max_px, max_px)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    rgba8_to_pixmap(rgba.width(), rgba.height(), rgba.as_raw())
}

#[cfg(target_vendor = "apple")]
fn decode_downsampled(path: &Path, max_px: u32) -> Option<Pixmap> {
    apple_decode::decode_downsampled(path, max_px)
}

#[cfg(target_vendor = "apple")]
mod apple_decode {
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use bamboo_slip::Pixmap;

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFURLRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFBooleanRef = *const c_void;
    type CGImageSourceRef = *const c_void;
    type CGImageRef = *const c_void;
    type CGColorSpaceRef = *const c_void;
    type CGContextRef = *const c_void;

    const CF_NUMBER_SINT32_TYPE: isize = 3;
    // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12) => 预乘 [R, G, B, A]
    const BITMAP_INFO_PREMUL_RGBA8: u32 = 1 | (4 << 12);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: CFBooleanRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFRelease(cf: CFTypeRef);
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: CFAllocatorRef,
            buffer: *const u8,
            buf_len: isize,
            is_directory: u8,
        ) -> CFURLRef;
        fn CFNumberCreate(
            allocator: CFAllocatorRef,
            the_type: isize,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
    }

    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
        static kCGImageSourceCreateThumbnailWithTransform: CFStringRef;
        static kCGImageSourceShouldCacheImmediately: CFStringRef;
        static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;
        fn CGImageSourceCreateWithURL(url: CFURLRef, options: CFDictionaryRef) -> CGImageSourceRef;
        fn CGImageSourceCreateThumbnailAtIndex(
            source: CGImageSourceRef,
            index: usize,
            options: CFDictionaryRef,
        ) -> CGImageRef;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGImageGetWidth(image: CGImageRef) -> usize;
        fn CGImageGetHeight(image: CGImageRef) -> usize;
        fn CGImageRelease(image: CGImageRef);
        fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
        fn CGColorSpaceRelease(space: CGColorSpaceRef);
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: CGColorSpaceRef,
            bitmap_info: u32,
        ) -> CGContextRef;
        fn CGContextDrawImage(ctx: CGContextRef, rect: CGRect, image: CGImageRef);
        fn CGContextRelease(ctx: CGContextRef);
    }

    struct CfGuard(CFTypeRef);
    impl Drop for CfGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    struct CgImageGuard(CGImageRef);
    impl Drop for CgImageGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CGImageRelease(self.0) };
            }
        }
    }

    struct CgColorSpaceGuard(CGColorSpaceRef);
    impl Drop for CgColorSpaceGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CGColorSpaceRelease(self.0) };
            }
        }
    }

    struct CgContextGuard(CGContextRef);
    impl Drop for CgContextGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CGContextRelease(self.0) };
            }
        }
    }

    pub(super) fn decode_downsampled(path: &Path, max_px: u32) -> Option<Pixmap> {
        let bytes = path.as_os_str().as_bytes();
        if bytes.is_empty() {
            return None;
        }
        // SAFETY: 按 Apple ImageIO / CoreGraphics / CoreFoundation 文档规范配对持有与释放 CF/CG 对象。
        unsafe {
            let url = CfGuard(CFURLCreateFromFileSystemRepresentation(
                std::ptr::null(),
                bytes.as_ptr(),
                bytes.len() as isize,
                0,
            ));
            if url.0.is_null() {
                return None;
            }
            let source = CfGuard(CGImageSourceCreateWithURL(url.0, std::ptr::null()));
            if source.0.is_null() {
                return None;
            }

            let max_i32 = max_px.clamp(32, 4096) as i32;
            let num = CfGuard(CFNumberCreate(
                std::ptr::null(),
                CF_NUMBER_SINT32_TYPE,
                (&raw const max_i32).cast::<c_void>(),
            ));
            if num.0.is_null() {
                return None;
            }

            let keys: [CFTypeRef; 4] = [
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceCreateThumbnailWithTransform,
                kCGImageSourceShouldCacheImmediately,
                kCGImageSourceThumbnailMaxPixelSize,
            ];
            let values: [CFTypeRef; 4] = [kCFBooleanTrue, kCFBooleanTrue, kCFBooleanTrue, num.0];
            let opts = CfGuard(CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            ));
            if opts.0.is_null() {
                return None;
            }

            let cg_img = CgImageGuard(CGImageSourceCreateThumbnailAtIndex(source.0, 0, opts.0));
            if cg_img.0.is_null() {
                return None;
            }
            let w = u32::try_from(CGImageGetWidth(cg_img.0)).ok()?;
            let h = u32::try_from(CGImageGetHeight(cg_img.0)).ok()?;
            if w == 0 || h == 0 {
                return None;
            }

            let mut pixmap = Pixmap::new(w, h)?;
            let space = CgColorSpaceGuard(CGColorSpaceCreateDeviceRGB());
            if space.0.is_null() {
                return None;
            }
            let ctx = CgContextGuard(CGBitmapContextCreate(
                pixmap.data_mut().as_mut_ptr().cast::<c_void>(),
                w as usize,
                h as usize,
                8,
                w as usize * 4,
                space.0,
                BITMAP_INFO_PREMUL_RGBA8,
            ));
            if ctx.0.is_null() {
                return None;
            }
            CGContextDrawImage(
                ctx.0,
                CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: f64::from(w),
                        height: f64::from(h),
                    },
                },
                cg_img.0,
            );
            Some(pixmap)
        }
    }
}
