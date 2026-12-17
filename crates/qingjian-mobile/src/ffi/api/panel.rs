//! 覆盖面板的开关，剪贴板与常用语的记录和编辑。

use std::ffi::c_char;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 查询当前是否有覆盖面板处于打开状态（非 0 表示是）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_has_open_panel(handle: *const QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_has_open_panel", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        u8::from(handle.keyboard.has_open_panel())
    })
}

/// 关闭当前覆盖面板回到键盘；若确实关掉了面板返回非 0。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_close_panel(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_close_panel", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.close_panel())
    })
}

/// 打开剪贴板或常用语面板（`phrases_first != 0` 直接定位到常用语页签）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_clipboard_panel(
    handle: *mut QjMobileHandle,
    phrases_first: u8,
) {
    ffi_guard("qj_mobile_open_clipboard_panel", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.open_clipboard_panel(phrases_first != 0);
    })
}

/// 打开功能面板（`tab < 0` 恢复上次页签，`0` 常用功能、`1` 键盘设置）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_functions_panel(handle: *mut QjMobileHandle, tab: i32) {
    ffi_guard("qj_mobile_open_functions_panel", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let explicit = (tab >= 0).then_some(tab as usize);
        handle.keyboard.open_functions_panel(explicit);
    })
}

/// 重新加载用户常用语到引擎并返回是否需要重画。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_reload_phrases(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_reload_phrases", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.reload_phrases())
    })
}

/// 通知剪贴板历史已更新，若剪贴板面板正开着则刷新数据并返回非 0。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_refresh_clipboard(handle: *mut QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_refresh_clipboard", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.refresh_clipboard())
    })
}

/// 把宿主读到的系统剪贴板文字写入本地历史，若剪贴板面板正开着则返回非 0 表示需要重画。
///
/// # Safety
/// `handle` 必须有效；`text` 若非空必须为有效 NUL 结尾 UTF-8 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_record_clipboard(
    handle: *mut QjMobileHandle,
    text: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_record_clipboard", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let Some(text) = (unsafe { c_str_opt(text) }) else {
            return 0;
        };
        u8::from(handle.keyboard.record_clipboard_text(text))
    })
}

/// 把宿主读到的系统剪贴板图片写入本地历史；若剪贴板面板正开着返回非 0 表示需要重画。
///
/// # Safety
/// `handle` 必须有效；`bytes` 必须指向至少 `len` 字节可读内存；`ext` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_record_clipboard_image(
    handle: *mut QjMobileHandle,
    bytes: *const u8,
    len: usize,
    ext: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_record_clipboard_image", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        if bytes.is_null() || len == 0 {
            return 0;
        }
        // SAFETY: 上面已排除空指针与 0 长度；调用方保证 `bytes` 指向至少 `len` 字节，且调用期间不被改写。
        let slice = unsafe { std::slice::from_raw_parts(bytes, len) };
        let ext = unsafe { c_str_opt(ext) }.unwrap_or("png");
        u8::from(handle.keyboard.record_clipboard_image(slice, ext))
    })
}

/// 修改第 `index` 条剪贴板文本（空串视为删除）；有变更返回非 0。
///
/// # Safety
/// `handle` 必须有效；`text` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_update_clip(
    handle: *mut QjMobileHandle,
    index: u32,
    text: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_update_clip", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let text = unsafe { c_str_opt(text) }.unwrap_or("");
        u8::from(handle.keyboard.update_clip_entry(index as usize, text))
    })
}

/// 新增或更新常用语（`index_plus_one == 0` 表示新增，`i + 1` 表示更新第 `i` 条）；成功返回非 0。
///
/// # Safety
/// `handle` 必须有效；`text`/`group`/`code` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_save_phrase(
    handle: *mut QjMobileHandle,
    index_plus_one: u32,
    text: *const c_char,
    group: *const c_char,
    code: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_save_phrase", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let Some(text) = (unsafe { c_str_opt(text) }) else {
            return 0;
        };
        let group = unsafe { c_str_opt(group) }.unwrap_or("");
        let code = unsafe { c_str_opt(code) }.unwrap_or("");
        let index = (index_plus_one > 0).then(|| (index_plus_one - 1) as usize);
        u8::from(handle.keyboard.save_phrase_entry(index, text, group, code))
    })
}

/// 导出常用语编辑器预填 JSON（`index_plus_one == 0` 表示新增，`i + 1` 表示编辑第 `i` 条）。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_phrase_editor_json(
    handle: *mut QjMobileHandle,
    index_plus_one: u32,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_phrase_editor_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let index = (index_plus_one > 0).then(|| (index_plus_one - 1) as usize);
        handle.last_query_text = handle.keyboard.phrase_editor_json(index);
        if !out_len.is_null() {
            unsafe { *out_len = handle.last_query_text.len() };
        }
        handle.last_query_text.as_ptr()
    })
}

/// 导出剪贴板页签当前可见的图片缩略图槽位 JSON（无图片或不在剪贴板页签返回空指针且 `*out_len = 0`）。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_visible_clipboard_images_json(
    handle: *mut QjMobileHandle,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_visible_clipboard_images_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text = handle.keyboard.visible_clipboard_images_json();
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
