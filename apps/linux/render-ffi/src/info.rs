//! C ABI 位图描述。
#[derive(Default)]
#[repr(C)]
pub struct ImageInfo {
    pub width: u32,

    pub height: u32,

    pub stride: u32,

    pub length: u64,

    pub pixels: *const u8,

    pub truncated: u32,

    pub layout_ns: u64,

    pub raster_ns: u64,
}
