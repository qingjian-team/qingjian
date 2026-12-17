//! 句柄的创建、销毁、尺寸、外观与重置。

use std::ffi::c_char;
use std::path::Path;

use crate::keyboard::MobileKeyboard;
use crate::layout::SurfaceMetrics;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;
use crate::ffi::types::QjMetrics;

/// 创建移动端键盘句柄。`data_dir` 为随包词库目录（UTF-8 C 字符串），`user_dir` 可为空指针。
/// 失败返回空指针。
///
/// # Safety
/// `data_dir` 必须是指向以 NUL 结尾的有效 UTF-8 C 字符串的指针；`user_dir` 若非空同理。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_create(
    data_dir: *const c_char,
    user_dir: *const c_char,
    metrics: QjMetrics,
    dark: u8,
) -> *mut QjMobileHandle {
    ffi_guard("qj_mobile_create", || {
        let Some(data_path) = (unsafe { c_str_opt(data_dir) }) else {
            return std::ptr::null_mut();
        };
        let user_path = unsafe { c_str_opt(user_dir) };
        let surface_metrics = SurfaceMetrics::from(metrics);
        match MobileKeyboard::open(
            Path::new(data_path),
            user_path.map(Path::new),
            surface_metrics,
            dark != 0,
        ) {
            Ok(keyboard) => Box::into_raw(Box::new(QjMobileHandle::new(keyboard))),
            Err(error) => {
                tracing::error!(%error, data_dir = data_path, "failed to create mobile keyboard handle");
                std::ptr::null_mut()
            }
        }
    })
}

/// 销毁键盘句柄并释放内存。
///
/// # Safety
/// `handle` 必须是由 [`qj_mobile_create`] 返回的有效指针或空指针，且不可重复释放。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_destroy(handle: *mut QjMobileHandle) {
    ffi_guard("qj_mobile_destroy", || {
        if !handle.is_null() {
            // SAFETY: 调用方保证 `handle` 来自 `qj_mobile_create` 的 `Box::into_raw` 且只释放这一次。
            let _ = unsafe { Box::from_raw(handle) };
        }
    })
}

/// 更新容器几何参数（尺寸、缩放、安全区、地球键可见性）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_resize(handle: *mut QjMobileHandle, metrics: QjMetrics) {
    ffi_guard("qj_mobile_resize", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.resize(SurfaceMetrics::from(metrics));
    })
}

/// 重置当前组句会话并落盘学习数据（焦点切换 / 键盘收起）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_reset(handle: *mut QjMobileHandle) {
    ffi_guard("qj_mobile_reset", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.pending_commands.clear();
        handle.keyboard.reset_session();
    })
}

/// 响应系统内存警告：立即释放底图缓存与文字缓存，并落盘学习数据。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_memory_warning(handle: *mut QjMobileHandle) {
    ffi_guard("qj_mobile_memory_warning", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.on_memory_warning();
    })
}

/// 收尾当前组句（上屏拼音原始串 / 日语平假名 / 注音首候选），返回入队命令数。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_settle(handle: *mut QjMobileHandle) -> u32 {
    ffi_guard("qj_mobile_settle", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let commands = handle.keyboard.settle_session();
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}

/// 切换主题与深浅模式。`theme_id` 为空时使用缺省青简主题。
///
/// # Safety
/// `handle` 必须有效；`theme_id` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_appearance(
    handle: *mut QjMobileHandle,
    theme_id: *const c_char,
    dark: u8,
) {
    ffi_guard("qj_mobile_set_appearance", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let theme = unsafe { c_str_opt(theme_id) }.unwrap_or("qingjian");
        handle.keyboard.set_appearance(theme, dark != 0);
    })
}

/// 更新回车键文案。
///
/// # Safety
/// `handle` 必须有效；`label` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_return_label(
    handle: *mut QjMobileHandle,
    label: *const c_char,
) {
    ffi_guard("qj_mobile_set_return_label", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        if let Some(label) = unsafe { c_str_opt(label) } {
            handle.keyboard.set_return_label(label);
        }
    })
}
