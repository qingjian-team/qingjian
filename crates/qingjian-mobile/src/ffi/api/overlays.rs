//! 共享自绘浮层（顶部提示条、验证码胶囊、同步霓虹灯、全屏图片预览）的 C ABI 出口。

use std::ffi::c_char;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 在候选条区域显示一条轻提示；返回需要预约的下次 tick 毫秒数（0 表示无需预约）。
///
/// # Safety
/// `handle` 必须有效；`message`、`action_id` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_show_notice(
    handle: *mut QjMobileHandle,
    message: *const c_char,
    action_id: *const c_char,
    duration_ms: u64,
    now_ms: u64,
) -> u64 {
    ffi_guard("qj_mobile_show_notice", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let message = unsafe { c_str_opt(message) }.unwrap_or("");
        let action_id = unsafe { c_str_opt(action_id) }.unwrap_or("");
        handle
            .keyboard
            .show_notice(message, action_id, duration_ms, now_ms)
            .unwrap_or(0)
    })
}

/// 隐藏顶部提示条；若此前显示中返回非 0。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_hide_notice(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_hide_notice", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.hide_notice())
    })
}

/// 查询当前是否正显示顶部提示条（非 0 表示是）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_has_notice(handle: *const QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_has_notice", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        u8::from(handle.keyboard.has_notice())
    })
}

/// 读取当前顶部提示条文案 UTF-8 字节（未显示时返回 null 且 `*out_len = 0`）。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_notice_text(
    handle: *mut QjMobileHandle,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_notice_text", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text.clear();
        handle
            .last_query_text
            .push_str(handle.keyboard.notice_text());
        if !out_len.is_null() {
            unsafe { *out_len = handle.last_query_text.len() };
        }
        if handle.last_query_text.is_empty() {
            std::ptr::null()
        } else {
            handle.last_query_text.as_ptr()
        }
    })
}

/// 在候选条居中显示验证码一键填入胶囊；返回需要预约的下次 tick 毫秒数。
///
/// # Safety
/// `handle` 必须有效；`code` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_show_otp(
    handle: *mut QjMobileHandle,
    code: *const c_char,
    expires_in_ms: u64,
    now_ms: u64,
) -> u64 {
    ffi_guard("qj_mobile_show_otp", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let code = unsafe { c_str_opt(code) }.unwrap_or("");
        handle
            .keyboard
            .show_otp_suggestion(code, expires_in_ms, now_ms)
            .unwrap_or(0)
    })
}

/// 隐藏验证码胶囊；若此前显示中返回非 0。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_hide_otp(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_hide_otp", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.hide_otp_suggestion())
    })
}

/// 触发同步边缘霓虹灯（`phase`: `"started"` / `"progress"` / `"finished"` / `"failed"` / `"stop"`）。
/// 返回需要预约的下次 tick 毫秒数（0 表示动画已结束）。
///
/// # Safety
/// `handle` 必须有效；`phase` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_trigger_sync_neon(
    handle: *mut QjMobileHandle,
    phase: *const c_char,
    speed_bytes_per_sec: u64,
    animated: u8,
    now_ms: u64,
) -> u64 {
    ffi_guard("qj_mobile_trigger_sync_neon", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let phase = unsafe { c_str_opt(phase) }.unwrap_or("");
        let (_, next) =
            handle
                .keyboard
                .trigger_sync_neon(phase, speed_bytes_per_sec, animated != 0, now_ms);
        next.unwrap_or(0)
    })
}

/// 打开全屏剪贴板图片预览浮层；成功返回非 0。
///
/// # Safety
/// `handle` 必须有效；`path` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_image_preview(
    handle: *mut QjMobileHandle,
    path: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_open_image_preview", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let path = unsafe { c_str_opt(path) }.unwrap_or("");
        u8::from(handle.keyboard.open_image_preview(path))
    })
}

/// 关闭全屏图片预览并释放缓存；若此前开着返回非 0。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_close_image_preview(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_close_image_preview", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.close_image_preview())
    })
}

/// 查询当前是否正展示全屏图片预览（非 0 表示是）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_has_image_preview(handle: *const QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_has_image_preview", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        u8::from(handle.keyboard.has_image_preview())
    })
}

/// 查询当前已缓存的剪贴板缩略图张数（供端到端校验内存释放）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_clip_thumb_cache_count(handle: *const QjMobileHandle) -> u32 {
    ffi_guard("qj_mobile_clip_thumb_cache_count", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        handle.keyboard.overlay_image_cache_stats().0 as u32
    })
}
