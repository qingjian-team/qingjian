//! C ABI 帧视图：当前帧像素缓冲的零拷贝只读借用。

/// 当前帧的只读像素视图。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct QjFrameView {
    /// 指向预乘 RGBA8 帧缓冲首地址（零拷贝只读视图，有效期至下一次修改/渲染/销毁句柄）。
    pub pixels: *const u8,

    /// 缓冲总字节数。
    pub byte_len: usize,

    /// 像素宽度。
    pub width: u32,

    /// 像素高度。
    pub height: u32,

    /// 行跨度字节数（`width * 4`）。
    pub stride_bytes: usize,
}

impl Default for QjFrameView {
    fn default() -> Self {
        Self {
            pixels: std::ptr::null(),
            byte_len: 0,
            width: 0,
            height: 0,
            stride_bytes: 0,
        }
    }
}
