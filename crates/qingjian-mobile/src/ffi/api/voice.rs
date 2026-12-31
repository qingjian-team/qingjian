//! 语音面板与语音上屏。

use std::ffi::c_char;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 打开或关闭全自绘语音输入面板，以及推送录音音量 / 识别中态。
///
/// # Safety
/// `handle` 必须有效；`action_label` 若非空必须为有效 NUL 结尾 UTF-8 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_voice_panel(
    handle: *mut QjMobileHandle,
    holding: u8,
    action_label: *const c_char,
) {
    ffi_guard("qj_mobile_open_voice_panel", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let label = unsafe { c_str_opt(action_label) }.unwrap_or("完成");
        handle.keyboard.open_voice_panel(holding != 0, label);
    })
}

/// 关闭语音输入面板。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_close_voice_panel(handle: *mut QjMobileHandle) {
    ffi_guard("qj_mobile_close_voice_panel", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.close_voice_panel();
    })
}

/// 推入一帧录音音量（0.0..=1.0），返回非 0 表示需要重画。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_push_voice_level(handle: *mut QjMobileHandle, level: f32) -> u8 {
    ffi_guard("qj_mobile_push_voice_level", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.push_voice_level(level))
    })
}

/// 语音面板显示「准备中…」，收到第一帧音量后自动转为可以说话；返回非 0 表示需要重画。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_voice_preparing(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_set_voice_preparing", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.set_voice_preparing())
    })
}

/// 设置语音面板「正在识别…」态，返回非 0 表示需要重画。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_voice_recognizing(
    handle: *mut QjMobileHandle,
    recognizing: u8,
) -> u8 {
    ffi_guard("qj_mobile_set_voice_recognizing", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.set_voice_recognizing(recognizing != 0))
    })
}

/// 长按空格启动语音失败时回退为空格移光标模式（开启 `space_cursor` 时返回非 0）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_voice_hold_fallback(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_voice_hold_fallback", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.voice_hold_fallback())
    })
}

/// 语音识别结果经引擎上屏（转繁体并记入历史与统计），返回最终应上屏的 UTF-8 字节视图。
///
/// # Safety
/// `handle` 必须有效；`text` 若非空必须为合法 UTF-8 C 字符串；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_commit_voice(
    handle: *mut QjMobileHandle,
    text: *const c_char,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_commit_voice", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let Some(text) = (unsafe { c_str_opt(text) }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text = handle.keyboard.commit_voice(text);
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
