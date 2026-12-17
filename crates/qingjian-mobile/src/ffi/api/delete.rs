//! 删除键的划键与拖删。

use std::ffi::c_char;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 宿主在收到 `QJ_CMD_PREPARE_BACKSPACE` 时回传删除键按下前的光标前正文快照（传 NULL 清空）。
///
/// # Safety
/// `handle` 必须有效；`text` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_before_backspace(
    handle: *mut QjMobileHandle,
    text: *const c_char,
) {
    ffi_guard("qj_mobile_set_before_backspace", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        match unsafe { c_str_opt(text) } {
            Some(snapshot) => handle.keyboard.set_before_backspace(snapshot),
            None => handle.keyboard.clear_before_backspace(),
        }
    })
}

/// 删除键下滑删整行：传入当前光标前正文，返回还需从输入框删除的 UTF-8 后缀并内部挂好「撤销」。
///
/// # Safety
/// `handle` 必须有效；`remaining` 若非空必须为合法 UTF-8 C 字符串；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_apply_delete_line(
    handle: *mut QjMobileHandle,
    remaining: *const c_char,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_apply_delete_line", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let remaining = unsafe { c_str_opt(remaining) }.unwrap_or("");
        handle.last_query_text = handle.keyboard.apply_delete_line(remaining);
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

/// 删除键快速左划删一词：传入当前光标前正文，返回还需从输入框删除的 UTF-8 后缀并内部挂好「撤销」。
///
/// # Safety
/// `handle` 必须有效；`remaining` 若非空必须为合法 UTF-8 C 字符串；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_apply_delete_word(
    handle: *mut QjMobileHandle,
    remaining: *const c_char,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_apply_delete_word", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let remaining = unsafe { c_str_opt(remaining) }.unwrap_or("");
        handle.last_query_text = handle.keyboard.apply_delete_word(remaining);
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

/// 删除键左拖在非组句态删一格：`*out_continue == 0` 表示删不动应停循环，否则删除返回的后缀并继续。
///
/// # Safety
/// `handle` 必须有效；`remaining` 若非空必须为合法 UTF-8 C 字符串；`out_len`/`out_continue` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_apply_delete_drag_step(
    handle: *mut QjMobileHandle,
    remaining: *const c_char,
    out_len: *mut usize,
    out_continue: *mut u8,
) -> *const u8 {
    ffi_guard("qj_mobile_apply_delete_drag_step", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            if !out_continue.is_null() {
                unsafe { *out_continue = 0 };
            }
            return std::ptr::null();
        };
        let remaining = unsafe { c_str_opt(remaining) }.unwrap_or("");
        match handle.keyboard.apply_delete_drag_step(remaining) {
            Some(to_delete) => {
                handle.last_query_text = to_delete;
                if !out_len.is_null() {
                    unsafe { *out_len = handle.last_query_text.len() };
                }
                if !out_continue.is_null() {
                    unsafe { *out_continue = 1 };
                }
                if handle.last_query_text.is_empty() {
                    std::ptr::null()
                } else {
                    handle.last_query_text.as_ptr()
                }
            }
            None => {
                handle.last_query_text.clear();
                if !out_len.is_null() {
                    unsafe { *out_len = 0 };
                }
                if !out_continue.is_null() {
                    unsafe { *out_continue = 0 };
                }
                std::ptr::null()
            }
        }
    })
}

/// 删除键左拖在非组句态松手结算：传入当前光标前正文，净删除非空时挂「撤销」并返回非 0 表示候选条需重绘。
///
/// # Safety
/// `handle` 必须有效；`now_before_cursor` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_finish_delete_drag(
    handle: *mut QjMobileHandle,
    now_before_cursor: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_finish_delete_drag", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let now = unsafe { c_str_opt(now_before_cursor) }.unwrap_or("");
        u8::from(handle.keyboard.finish_delete_drag(now))
    })
}
