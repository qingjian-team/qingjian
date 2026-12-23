//! 脏矩形像素拷贝辅助：紧凑拷贝、带行跨度直写与预乘 BGRA8 转换（Android / iOS 贴屏共用）。

use bamboo_slip::{DirtyRect, Pixmap};

/// 把 `dirty` 区域紧凑拷贝到 `out`（Android `patchBitmap` 兜底路径）。
pub(in crate::surface) fn copy_dirty_to(
    pixmap: Option<&Pixmap>,
    dirty: DirtyRect,
    out: &mut [u8],
) -> bool {
    let Some(pixmap) = pixmap else {
        return false;
    };
    if dirty.is_empty() {
        return true;
    }
    if dirty.right() > pixmap.width() || dirty.bottom() > pixmap.height() {
        return false;
    }
    let row_bytes = dirty.width as usize * 4;
    let Some(needed) = row_bytes.checked_mul(dirty.height as usize) else {
        return false;
    };
    if out.len() < needed {
        return false;
    }
    let src = pixmap.data();
    let src_stride = pixmap.width() as usize * 4;
    let x_bytes = dirty.x as usize * 4;
    for row in 0..dirty.height as usize {
        let src_start = (dirty.y as usize + row) * src_stride + x_bytes;
        let dst_start = row * row_bytes;
        out[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    true
}

/// 把 `dirty` 区域按行零中间缓冲直接写进带行跨度的外部锁定帧缓冲（Android `AndroidBitmap_lockPixels` / iOS `IOSurface`）。
pub(in crate::surface) fn copy_dirty_to_strided(
    pixmap: Option<&Pixmap>,
    dirty: DirtyRect,
    dst: &mut [u8],
    dst_stride_bytes: usize,
) -> bool {
    let Some(pixmap) = pixmap else {
        return false;
    };
    if dirty.is_empty() {
        return true;
    }
    if dirty.right() > pixmap.width() || dirty.bottom() > pixmap.height() {
        return false;
    }
    let x_bytes = dirty.x as usize * 4;
    let row_bytes = dirty.width as usize * 4;
    let Some(row_end) = x_bytes.checked_add(row_bytes) else {
        return false;
    };
    if row_end > dst_stride_bytes {
        return false;
    }
    let last_row = dirty.bottom() as usize - 1;
    let Some(min_len) = last_row
        .checked_mul(dst_stride_bytes)
        .and_then(|offset| offset.checked_add(row_end))
    else {
        return false;
    };
    if dst.len() < min_len {
        return false;
    }
    let src = pixmap.data();
    let src_stride = pixmap.width() as usize * 4;
    for row in dirty.y as usize..dirty.bottom() as usize {
        let src_start = row * src_stride + x_bytes;
        let dst_start = row * dst_stride_bytes + x_bytes;
        dst[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    true
}

/// 把 `dirty` 区域按行转为预乘 BGRA8 直接写入外部带 stride 的锁定帧缓冲（供 iOS `IOSurface` `kCVPixelFormatType_32BGRA` 零拷贝呈现）。
pub(in crate::surface) fn copy_dirty_to_bgra_strided(
    pixmap: Option<&Pixmap>,
    dirty: DirtyRect,
    dst: &mut [u8],
    dst_stride_bytes: usize,
) -> bool {
    let Some(pixmap) = pixmap else {
        return false;
    };
    if dirty.is_empty() {
        return true;
    }
    if dirty.right() > pixmap.width() || dirty.bottom() > pixmap.height() {
        return false;
    }
    let x_bytes = dirty.x as usize * 4;
    let row_bytes = dirty.width as usize * 4;
    let Some(row_end) = x_bytes.checked_add(row_bytes) else {
        return false;
    };
    if row_end > dst_stride_bytes {
        return false;
    }
    let last_row = dirty.bottom() as usize - 1;
    let Some(min_len) = last_row
        .checked_mul(dst_stride_bytes)
        .and_then(|offset| offset.checked_add(row_end))
    else {
        return false;
    };
    if dst.len() < min_len {
        return false;
    }
    let src = pixmap.data();
    let src_stride = pixmap.width() as usize * 4;
    for row in dirty.y as usize..dirty.bottom() as usize {
        let src_row = &src[row * src_stride + x_bytes..row * src_stride + x_bytes + row_bytes];
        let dst_row = &mut dst
            [row * dst_stride_bytes + x_bytes..row * dst_stride_bytes + x_bytes + row_bytes];
        for (s, d) in src_row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
        {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
    }
    true
}
