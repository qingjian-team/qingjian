//! 出帧：渲染、零拷贝视图、脏矩形拷贝与无障碍节点。

use bamboo_slip::DirtyRect;

use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;
use crate::ffi::types::{QjDirtyRect, QjFrameView};

/// 渲染当前帧并返回脏矩形；空矩形表示本帧无需贴屏。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_render(handle: *mut QjMobileHandle) -> QjDirtyRect {
    ffi_guard("qj_mobile_render", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return QjDirtyRect::default();
        };
        match handle.keyboard.render() {
            Ok(dirty) => QjDirtyRect::from(dirty),
            Err(error) => {
                tracing::error!(%error, "mobile frame render failed");
                QjDirtyRect::default()
            }
        }
    })
}

/// 获取当前帧的零拷贝只读像素视图（预乘 RGBA8）。
///
/// # Safety
/// `handle` 必须有效；返回指针有效期至下一次调用改变帧状态的 API 或销毁句柄。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_frame_view(handle: *const QjMobileHandle) -> QjFrameView {
    ffi_guard("qj_mobile_frame_view", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return QjFrameView::default();
        };
        let Some(pixels) = handle.keyboard.pixels() else {
            return QjFrameView::default();
        };
        let (width, height) = handle.keyboard.size();
        QjFrameView {
            pixels: pixels.as_ptr(),
            byte_len: pixels.len(),
            width,
            height,
            stride_bytes: width as usize * 4,
        }
    })
}

/// 把 `dirty` 区域直接按行写入外部带 stride 的像素缓冲（例如锁定后的 `IOSurface` 基准地址）。
/// 成功返回 1，失败返回 0。
///
/// # Safety
/// `handle` 必须有效；`dst` 必须指向至少 `dst_len` 字节的可写内存。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_copy_dirty_strided(
    handle: *const QjMobileHandle,
    dirty: QjDirtyRect,
    dst: *mut u8,
    dst_len: usize,
    dst_stride_bytes: usize,
) -> u8 {
    ffi_guard("qj_mobile_copy_dirty_strided", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        if dst.is_null() {
            return 0;
        }
        // SAFETY: 上面已排除空指针；调用方保证 `dst` 可写 `dst_len` 字节且调用期间没有别的引用。
        let slice = unsafe { std::slice::from_raw_parts_mut(dst, dst_len) };
        u8::from(handle.keyboard.copy_dirty_to_strided(
            DirtyRect::from(dirty),
            slice,
            dst_stride_bytes,
        ))
    })
}

/// 把 `dirty` 区域按行转为预乘 BGRA8 直接写入外部带 stride 的像素缓冲（供 iOS `IOSurface` `32BGRA` 零拷贝呈屏）。
/// 成功返回 1，失败返回 0。
///
/// # Safety
/// `handle` 必须有效；`dst` 必须指向至少 `dst_len` 字节的可写内存。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_copy_dirty_bgra_strided(
    handle: *const QjMobileHandle,
    dirty: QjDirtyRect,
    dst: *mut u8,
    dst_len: usize,
    dst_stride_bytes: usize,
) -> u8 {
    ffi_guard("qj_mobile_copy_dirty_bgra_strided", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        if dst.is_null() {
            return 0;
        }
        // SAFETY: 上面已排除空指针；调用方保证 `dst` 可写 `dst_len` 字节且调用期间没有别的引用。
        let slice = unsafe { std::slice::from_raw_parts_mut(dst, dst_len) };
        u8::from(handle.keyboard.copy_dirty_to_bgra_strided(
            DirtyRect::from(dirty),
            slice,
            dst_stride_bytes,
        ))
    })
}

/// 导出当前帧无障碍节点 JSON（指针有效期至下次调用查询类 API 或销毁句柄）。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_accessibility_json(
    handle: *mut QjMobileHandle,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_accessibility_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text = handle.keyboard.accessibility_nodes_json();
        if !out_len.is_null() {
            unsafe { *out_len = handle.last_query_text.len() };
        }
        handle.last_query_text.as_ptr()
    })
}
