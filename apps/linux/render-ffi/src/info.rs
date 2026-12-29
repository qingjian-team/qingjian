//! C ABI 位图描述。
#[derive(Default)]
#[repr(C)]
pub struct ImageInfo {
    pub width: u32,

    pub height: u32,

    /// 内容区在位图里的位置与大小：四周是投影，摆窗口按内容区对光标。
    pub content_x: u32,

    pub content_y: u32,

    pub content_width: u32,

    pub content_height: u32,

    pub stride: u32,

    pub length: u64,

    pub pixels: *const u8,

    pub truncated: u32,

    pub layout_ns: u64,

    pub raster_ns: u64,
}
