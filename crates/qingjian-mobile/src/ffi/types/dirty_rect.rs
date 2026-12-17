//! C ABI 脏矩形：本帧需要重新贴屏的像素区域。

use bamboo_slip::DirtyRect;

/// 本帧变了的像素区域；宽或高为 0 表示无需贴屏。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QjDirtyRect {
    /// 左上角 x（像素）。
    pub x: u32,

    /// 左上角 y（像素）。
    pub y: u32,

    /// 宽度（像素）；为 0 表示空矩形。
    pub width: u32,

    /// 高度（像素）；为 0 表示空矩形。
    pub height: u32,
}

impl From<DirtyRect> for QjDirtyRect {
    fn from(value: DirtyRect) -> Self {
        Self {
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
        }
    }
}

impl From<QjDirtyRect> for DirtyRect {
    fn from(value: QjDirtyRect) -> Self {
        Self {
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
        }
    }
}
