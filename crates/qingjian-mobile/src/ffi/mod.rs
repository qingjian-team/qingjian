//! 面向 iOS Swift 薄壳的零 JSON、零拷贝高频 C ABI。

use std::ffi::{CStr, c_char};

mod api;
pub(crate) mod cloud_bridge;
pub(crate) mod guard;
mod handle;
mod types;

pub use api::chat::{
    qj_chat_connection_test, qj_chat_failure, qj_chat_feed, qj_chat_free, qj_chat_request_json,
    qj_chat_result, qj_chat_translate,
};
pub use api::cloud::{
    qj_mobile_prediction_active, qj_mobile_push_gloss_response, qj_mobile_push_prediction_response,
    qj_mobile_set_cloud_bridge, qj_mobile_take_gloss_request_json,
    qj_mobile_take_prediction_request_json,
};
pub use api::config::{
    qj_mobile_set_clipboard_limit, qj_mobile_set_code_highlight, qj_mobile_set_code_input_mode,
    qj_mobile_set_code_scheme, qj_mobile_set_contacts_with_details, qj_mobile_set_delete_gestures,
    qj_mobile_set_flick_down_edit, qj_mobile_set_gesture_config, qj_mobile_set_has_selection,
    qj_mobile_set_input_context, qj_mobile_set_metered, qj_mobile_set_mode,
    qj_mobile_set_options_json, qj_mobile_set_show_period_key, qj_mobile_set_shuangpin,
    qj_mobile_set_split_config, qj_mobile_set_surrounding, qj_mobile_set_symbol_prefs,
    qj_mobile_set_text_scales, qj_mobile_set_traditional, qj_mobile_set_wubi,
    qj_mobile_symbol_presets_json,
};
pub use api::delete::{
    qj_mobile_apply_delete_drag_step, qj_mobile_apply_delete_line, qj_mobile_apply_delete_word,
    qj_mobile_finish_delete_drag, qj_mobile_set_before_backspace,
};
pub use api::frame::{
    qj_mobile_accessibility_json, qj_mobile_copy_dirty_bgra_strided, qj_mobile_copy_dirty_strided,
    qj_mobile_frame_view, qj_mobile_render,
};
pub use api::input::{
    qj_mobile_complete, qj_mobile_detect_otp, qj_mobile_next_command, qj_mobile_offer_undo_clear,
    qj_mobile_preedit, qj_mobile_tick, qj_mobile_touch,
};
pub use api::lifecycle::{
    qj_mobile_create, qj_mobile_destroy, qj_mobile_memory_warning, qj_mobile_reset,
    qj_mobile_resize, qj_mobile_set_appearance, qj_mobile_set_return_label, qj_mobile_settle,
};
pub use api::overlays::{
    qj_mobile_clip_thumb_cache_count, qj_mobile_close_image_preview, qj_mobile_has_image_preview,
    qj_mobile_has_notice, qj_mobile_hide_notice, qj_mobile_hide_otp, qj_mobile_notice_text,
    qj_mobile_open_image_preview, qj_mobile_show_notice, qj_mobile_show_otp,
    qj_mobile_trigger_sync_neon,
};
pub use api::panel::{
    qj_mobile_close_panel, qj_mobile_has_open_panel, qj_mobile_open_clipboard_panel,
    qj_mobile_open_functions_panel, qj_mobile_phrase_editor_json, qj_mobile_record_clipboard,
    qj_mobile_record_clipboard_image, qj_mobile_refresh_clipboard, qj_mobile_save_phrase,
    qj_mobile_update_clip, qj_mobile_visible_clipboard_images_json,
};
pub use api::top_bar::{
    qj_mobile_close_top_bar, qj_mobile_extra_top_height_pt, qj_mobile_has_top_bar,
    qj_mobile_open_clip_editor, qj_mobile_open_phrase_editor, qj_mobile_open_translate_bar,
    qj_mobile_set_translate_error, qj_mobile_set_translate_result,
};
pub use api::voice::{qj_mobile_commit_voice, qj_mobile_voice_hold_fallback};
pub use handle::QjMobileHandle;
pub use types::{
    QJ_HAPTIC_HOLD, QJ_HAPTIC_NONE, QJ_HAPTIC_TAP, QjCommand, QjCommandKind, QjDirtyRect,
    QjFrameView, QjMetrics, QjTouchPhase, QjTouchResult,
};

/// 空指针或不是 UTF-8 时为 `None`。
///
/// # Safety
/// `ptr` 非空时必须指向以 NUL 结尾、在返回的借用存活期间不被改写或释放的 C 字符串。
pub(crate) unsafe fn c_str_opt<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}
