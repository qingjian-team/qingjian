//! 宿主 App 专属服务 C FFI（仅 `host-services` 特性启用，绝不链入 iOS `.appex` 键盘扩展）。
//!
//! 承载：
//! - 火山引擎豆包流式语音识别（`qingjian-voice`）
//! - 局域网剪贴板同步（`qingjian-clipboard-sync`，SPAKE2 + Noise XX）
//! - 词库导入与列表、在线词库/释义下载、生词本、输入统计、学习数据导出与清理

pub mod clipboard_sync;
pub mod store;
pub mod voice;

use crate::ffi::guard::ffi_guard;

use std::ffi::{CString, c_char};

pub use clipboard_sync::{
    qj_host_clipboard_sync_begin_pairing, qj_host_clipboard_sync_cancel_pairing,
    qj_host_clipboard_sync_changed, qj_host_clipboard_sync_default_name,
    qj_host_clipboard_sync_devices, qj_host_clipboard_sync_found, qj_host_clipboard_sync_gone,
    qj_host_clipboard_sync_info, qj_host_clipboard_sync_join, qj_host_clipboard_sync_poll,
    qj_host_clipboard_sync_start, qj_host_clipboard_sync_stop, qj_host_clipboard_sync_unpair,
    qj_host_clipboard_sync_watch,
};
pub use store::dictionaries::qj_host_dictionaries_json;
pub use store::downloads::qj_host_downloads_json;
pub use store::schemes::qj_host_schemes_json;
pub use store::stats::qj_host_stats_detail_json;
pub use store::vocabulary::qj_host_vocabulary_json;
pub use store::{
    qj_host_clear_learning, qj_host_has_glossary, qj_host_learning_export_files_json,
    qj_host_themes_json,
};
pub use voice::{
    qj_host_voice_cancel, qj_host_voice_feed, qj_host_voice_finish, qj_host_voice_poll,
    qj_host_voice_start, qj_host_voice_test,
};

/// 释放所有 `qj_host_*` 返回的堆分配 C 字符串。
///
/// # Safety
/// `ptr` 必须为空指针或由本 crate `qj_host_*` 接口返回的指针，且不可重复释放。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_string_free(ptr: *mut c_char) {
    ffi_guard("qj_host_string_free", || {
        if !ptr.is_null() {
            // SAFETY: 调用方保证 `ptr` 来自本 crate 的 `CString::into_raw` 且只释放这一次。
            drop(unsafe { CString::from_raw(ptr) });
        }
    })
}

pub(crate) fn into_c_string(text: String) -> *mut c_char {
    let sanitized = if text.as_bytes().contains(&0) {
        text.replace('\0', "")
    } else {
        text
    };
    CString::new(sanitized)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}
