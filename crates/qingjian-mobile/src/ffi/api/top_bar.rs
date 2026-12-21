//! 顶部自绘浮条（常用语 / 剪贴板编辑条、快捷翻译条）的 C ABI 出口。

use std::ffi::c_char;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 查询当前顶部浮条逻辑高度（点；未打开返回 0）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_extra_top_height_pt(handle: *const QjMobileHandle) -> f32 {
    ffi_guard("qj_mobile_extra_top_height_pt", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0.0;
        };
        handle.keyboard.extra_top_height_pt()
    })
}

/// 查询当前是否有顶部浮条打开（非 0 表示是）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_has_top_bar(handle: *const QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_has_top_bar", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        u8::from(handle.keyboard.has_top_bar())
    })
}

/// 打开常用语新增/编辑浮条（`index_plus_one == 0` 表示新增，`i + 1` 表示编辑第 `i` 条）；返回入队命令数。
///
/// # Safety
/// `handle` 必须有效；`group` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_phrase_editor(
    handle: *mut QjMobileHandle,
    index_plus_one: u32,
    group: *const c_char,
) -> u32 {
    ffi_guard("qj_mobile_open_phrase_editor", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let group = unsafe { c_str_opt(group) }.unwrap_or("");
        let index = (index_plus_one > 0).then(|| (index_plus_one - 1) as usize);
        let cmds = handle.keyboard.open_phrase_editor(index, group);
        let count = cmds.len() as u32;
        handle.pending_commands.extend(cmds);
        count
    })
}

/// 打开剪贴板条目编辑浮条；返回入队命令数。
///
/// # Safety
/// `handle` 必须有效；`text` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_clip_editor(
    handle: *mut QjMobileHandle,
    index: u32,
    text: *const c_char,
) -> u32 {
    ffi_guard("qj_mobile_open_clip_editor", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let text = unsafe { c_str_opt(text) }.unwrap_or("");
        let cmds = handle.keyboard.open_clip_editor(index as usize, text);
        let count = cmds.len() as u32;
        handle.pending_commands.extend(cmds);
        count
    })
}

/// 打开快捷翻译条（`source`/`target` 为语种代码如 `"zh"`/`"en"`）；返回入队命令数。
///
/// # Safety
/// `handle` 必须有效；`source`/`target` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_open_translate_bar(
    handle: *mut QjMobileHandle,
    source: *const c_char,
    target: *const c_char,
) -> u32 {
    ffi_guard("qj_mobile_open_translate_bar", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let source = unsafe { c_str_opt(source) }.unwrap_or("zh");
        let target = unsafe { c_str_opt(target) }.unwrap_or("en");
        let cmds = handle.keyboard.open_translate_bar(source, target);
        let count = cmds.len() as u32;
        handle.pending_commands.extend(cmds);
        count
    })
}

/// 关闭当前顶部浮条；`confirm_translate != 0` 时若翻译条有译文会顺带提交；返回入队命令数。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_close_top_bar(
    handle: *mut QjMobileHandle,
    confirm_translate: u8,
) -> u32 {
    ffi_guard("qj_mobile_close_top_bar", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let cmds = handle.keyboard.close_top_bar(confirm_translate != 0);
        let count = cmds.len() as u32;
        handle.pending_commands.extend(cmds);
        count
    })
}

/// 回传快捷翻译成功结果；有状态变化返回非 0（宿主需重绘并同步 `preedit`）。
///
/// # Safety
/// `handle` 必须有效；`translated` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_translate_result(
    handle: *mut QjMobileHandle,
    seq: u64,
    translated: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_set_translate_result", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let translated = unsafe { c_str_opt(translated) }.unwrap_or("");
        u8::from(handle.keyboard.set_translate_result(seq, translated))
    })
}

/// 回传快捷翻译失败原因；有状态变化返回非 0。
///
/// # Safety
/// `handle` 必须有效；`message` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_translate_error(
    handle: *mut QjMobileHandle,
    seq: u64,
    message: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_set_translate_error", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let message = unsafe { c_str_opt(message) }.unwrap_or("翻译失败");
        u8::from(handle.keyboard.set_translate_error(seq, message))
    })
}
