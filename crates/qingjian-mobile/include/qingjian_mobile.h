#ifndef QINGJIAN_MOBILE_H
#define QINGJIAN_MOBILE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct QjMobileHandle QjMobileHandle;
typedef struct QjChatCall QjChatCall;

typedef uint8_t QjTouchPhase;
enum {
    QJ_TOUCH_DOWN = 0,
    QJ_TOUCH_MOVE = 1,
    QJ_TOUCH_UP = 2,
    QJ_TOUCH_CANCEL = 3,
};

typedef uint8_t QjCommandKind;
enum {
    QJ_CMD_NONE = 0,
    QJ_CMD_COMMIT_TEXT = 1,
    QJ_CMD_DELETE_BACKWARD = 2,
    QJ_CMD_INSERT_NEWLINE = 3,
    QJ_CMD_ADVANCE_INPUT_MODE = 4,
    QJ_CMD_MOVE_CURSOR = 5,
    QJ_CMD_CLEAR_BEFORE_CURSOR = 6,
    QJ_CMD_HIDE_KEYBOARD = 7,
    QJ_CMD_EDIT_ACTION = 8,
    QJ_CMD_OPEN_SETTINGS = 9,
    QJ_CMD_OPEN_VOICE = 10,
    QJ_CMD_OPEN_TRANSLATE = 11,
    QJ_CMD_OPEN_CLIPBOARD = 12,
    QJ_CMD_SET_SETTING = 13,
    QJ_CMD_SET_HEIGHT_PERCENT = 14,
    QJ_CMD_COPY_TO_CLIPBOARD = 15,
    QJ_CMD_CLIPBOARD_CHANGED = 16,
    QJ_CMD_VOICE_HOLD_START = 17,
    QJ_CMD_VOICE_CANCEL = 18,
    QJ_CMD_VOICE_FINISH = 19,
    QJ_CMD_COMMIT_IMAGE = 22,
    QJ_CMD_SAVE_IMAGE = 23,
    QJ_CMD_COMMIT_PAIR = 24,
    QJ_CMD_SKIP_CLOSER = 25,
    QJ_CMD_DELETE_PAIR = 26,
    QJ_CMD_SHOW_NOTICE = 28,
    QJ_CMD_PREPARE_BACKSPACE = 29,
    QJ_CMD_TOGGLE_GAME_KEYBOARD = 30,
    QJ_CMD_DELETE_LINE = 31,
    QJ_CMD_DELETE_WORD = 32,
    QJ_CMD_DELETE_DRAG_STEP = 33,
    QJ_CMD_END_DELETE_DRAG = 34,
    QJ_CMD_TOP_BAR_HEIGHT_CHANGED = 35,
    QJ_CMD_TRANSLATE_REQUEST = 36,
    QJ_CMD_TRANSLATE_CANCEL = 37,
    QJ_CMD_NOTICE_ACTION = 38,
    QJ_CMD_OTP_CONSUMED = 39,
};

typedef struct QjMetrics {
    float width_pt;
    float height_pt;
    float scale;
    float safe_bottom_pt;
    uint8_t needs_globe_key;
    uint8_t full_width_punct;
    uint16_t height_percent;
} QjMetrics;

enum {
    QJ_HAPTIC_NONE = 0,
    QJ_HAPTIC_TAP = 1,
    QJ_HAPTIC_HOLD = 2,
};

typedef struct QjTouchResult {
    uint8_t haptic;
    uint8_t needs_render;
    uint32_t command_count;
    uint64_t next_tick_ms;
} QjTouchResult;

typedef struct QjCommand {
    QjCommandKind kind;
    uint32_t delete_count;
    int32_t cursor_delta;
    uint8_t edit_op;
    uint8_t edit_selecting;
    const uint8_t *text_ptr;
    size_t text_len;
} QjCommand;

typedef struct QjDirtyRect {
    uint32_t x;
    uint32_t y;
    uint32_t width;
    uint32_t height;
} QjDirtyRect;

typedef struct QjFrameView {
    const uint8_t *pixels;
    size_t byte_len;
    uint32_t width;
    uint32_t height;
    size_t stride_bytes;
} QjFrameView;

QjMobileHandle *qj_mobile_create(
    const char *data_dir,
    const char *user_dir,
    QjMetrics metrics,
    uint8_t dark
);

void qj_mobile_destroy(QjMobileHandle *handle);

void qj_mobile_resize(QjMobileHandle *handle, QjMetrics metrics);

void qj_mobile_set_appearance(
    QjMobileHandle *handle,
    const char *theme_id,
    uint8_t dark
);

void qj_mobile_set_return_label(QjMobileHandle *handle, const char *label);

void qj_mobile_set_traditional(QjMobileHandle *handle, uint8_t enabled);

uint32_t qj_mobile_set_mode(QjMobileHandle *handle, uint8_t mode);

uint8_t qj_mobile_set_options_json(QjMobileHandle *handle, const char *json);

uint32_t qj_mobile_set_shuangpin(
    QjMobileHandle *handle,
    const char *scheme,
    uint8_t raw_preedit,
    uint8_t show_hints
);

uint32_t qj_mobile_set_wubi(
    QjMobileHandle *handle,
    uint8_t mixed,
    uint8_t clear_on_empty
);

uint32_t qj_mobile_set_code_scheme(
    QjMobileHandle *handle,
    const char *scheme,
    uint8_t mixed,
    uint8_t clear_on_empty
);

void qj_mobile_set_english_candidates(QjMobileHandle *handle, uint8_t enabled);

void qj_mobile_set_voice_hold_space(QjMobileHandle *handle, uint8_t enabled);

void qj_mobile_set_gesture_config(
    QjMobileHandle *handle,
    uint8_t flick_symbols,
    uint8_t flick_clear,
    uint8_t space_cursor,
    uint8_t swipe_input
);

void qj_mobile_set_delete_gestures(
    QjMobileHandle *handle,
    uint8_t flick_delete_line,
    uint8_t flick_delete_word,
    uint8_t by_char_chinese,
    uint8_t by_char_english
);

uint32_t qj_mobile_set_language(
    QjMobileHandle *handle,
    uint8_t language,
    uint8_t partner,
    uint8_t keep_chinese
);

void qj_mobile_set_flick_down_edit(
    QjMobileHandle *handle,
    uint8_t enabled
);

/* thumb_side: 0=标准, 1=左手便捷, 2=右手便捷 */
void qj_mobile_set_layout_prefs(
    QjMobileHandle *handle,
    uint8_t thumb_side,
    uint8_t long_press_upper
);

void qj_mobile_set_show_period_key(
    QjMobileHandle *handle,
    uint8_t enabled
);

/* mode: 0=关闭, 1=自动, 2=始终; duplicate_keys: 0/1; gap_percent: 50..=150 */
void qj_mobile_set_split_config(
    QjMobileHandle *handle,
    uint8_t mode,
    uint8_t duplicate_keys,
    uint16_t gap_percent
);

void qj_mobile_set_toolbar_csv(QjMobileHandle *handle, const char *csv);

void qj_mobile_set_symbol_prefs(
    QjMobileHandle *handle,
    const char *nine_key_punct,
    const char *common_symbols,
    uint8_t pin_common_symbols
);

const char *qj_mobile_symbol_presets_json(void);

void qj_mobile_set_quick_toggles(
    QjMobileHandle *handle,
    uint8_t haptic,
    uint8_t key_popup,
    uint8_t fullscreen_adapt,
    uint8_t keep_chinese
);

uint8_t qj_mobile_refresh_clipboard(QjMobileHandle *handle);

uint8_t qj_mobile_record_clipboard(QjMobileHandle *handle, const char *text);

int32_t qj_mobile_set_contacts_json(QjMobileHandle *handle, const char *json);

uint8_t qj_mobile_is_resizing(const QjMobileHandle *handle);

uint32_t qj_mobile_on_resize_drag(QjMobileHandle *handle, float delta_px, uint8_t done);

uint8_t qj_mobile_reload_phrases(QjMobileHandle *handle);

void qj_mobile_open_voice_panel(
    QjMobileHandle *handle,
    uint8_t holding,
    const char *action_label
);

void qj_mobile_close_voice_panel(QjMobileHandle *handle);

uint8_t qj_mobile_push_voice_level(QjMobileHandle *handle, float level);

uint8_t qj_mobile_set_voice_preparing(QjMobileHandle *handle);

uint8_t qj_mobile_set_voice_recognizing(QjMobileHandle *handle, uint8_t recognizing);

QjTouchResult qj_mobile_touch(
    QjMobileHandle *handle,
    uint64_t pointer_id,
    QjTouchPhase phase,
    float x_px,
    float y_px,
    uint64_t time_ms
);

QjTouchResult qj_mobile_tick(QjMobileHandle *handle, uint64_t now_ms);

QjCommand qj_mobile_next_command(QjMobileHandle *handle);

QjDirtyRect qj_mobile_render(QjMobileHandle *handle);

QjFrameView qj_mobile_frame_view(const QjMobileHandle *handle);

uint8_t qj_mobile_copy_dirty_strided(
    const QjMobileHandle *handle,
    QjDirtyRect dirty,
    uint8_t *dst,
    size_t dst_len,
    size_t dst_stride_bytes
);

uint8_t qj_mobile_copy_dirty_bgra_strided(
    const QjMobileHandle *handle,
    QjDirtyRect dirty,
    uint8_t *dst,
    size_t dst_len,
    size_t dst_stride_bytes
);

void qj_mobile_memory_warning(QjMobileHandle *handle);

void qj_mobile_reset(QjMobileHandle *handle);

const uint8_t *qj_mobile_accessibility_json(QjMobileHandle *handle, size_t *out_len);

const uint8_t *qj_mobile_preedit(QjMobileHandle *handle, size_t *out_len);

uint32_t qj_mobile_settle(QjMobileHandle *handle);

void qj_mobile_set_input_context(
    QjMobileHandle *handle,
    uint8_t direct_input,
    uint8_t plain_punctuation,
    uint8_t private_input,
    uint8_t numbers
);

uint8_t qj_mobile_set_has_selection(QjMobileHandle *handle, uint8_t has_selection);

void qj_mobile_offer_undo_clear(QjMobileHandle *handle, const char *text);

void qj_mobile_set_before_backspace(QjMobileHandle *handle, const char *text);

const uint8_t *qj_mobile_apply_delete_line(
    QjMobileHandle *handle,
    const char *remaining,
    size_t *out_len
);

const uint8_t *qj_mobile_apply_delete_word(
    QjMobileHandle *handle,
    const char *remaining,
    size_t *out_len
);

const uint8_t *qj_mobile_apply_delete_drag_step(
    QjMobileHandle *handle,
    const char *remaining,
    size_t *out_len,
    uint8_t *out_continue
);

uint8_t qj_mobile_finish_delete_drag(
    QjMobileHandle *handle,
    const char *now_before_cursor
);

uint8_t qj_mobile_complete(QjMobileHandle *handle, const char *before_cursor);

uint8_t qj_mobile_voice_hold_fallback(QjMobileHandle *handle);

void qj_mobile_set_text_scales(
    QjMobileHandle *handle,
    float text_scale,
    float key_text_scale
);

void qj_mobile_set_clipboard_limit(QjMobileHandle *handle, uint32_t limit);

void qj_mobile_set_code_highlight(QjMobileHandle *handle, uint8_t enabled);

uint8_t qj_mobile_has_open_panel(const QjMobileHandle *handle);

uint8_t qj_mobile_close_panel(QjMobileHandle *handle);

void qj_mobile_open_clipboard_panel(QjMobileHandle *handle, uint8_t phrases_first);

void qj_mobile_open_functions_panel(QjMobileHandle *handle, int32_t tab);

const uint8_t *qj_mobile_visible_clipboard_images_json(
    QjMobileHandle *handle,
    size_t *out_len
);

void qj_mobile_set_code_input_mode(QjMobileHandle *handle, uint8_t enabled);

const uint8_t *qj_mobile_commit_voice(
    QjMobileHandle *handle,
    const char *text,
    size_t *out_len
);

int32_t qj_mobile_set_contacts_with_details(
    QjMobileHandle *handle,
    const char *json,
    uint8_t details
);

uint8_t qj_mobile_record_clipboard_image(
    QjMobileHandle *handle,
    const uint8_t *bytes,
    size_t len,
    const char *ext
);

uint8_t qj_mobile_update_clip(
    QjMobileHandle *handle,
    uint32_t index,
    const char *text
);

uint8_t qj_mobile_save_phrase(
    QjMobileHandle *handle,
    uint32_t index_plus_one,
    const char *text,
    const char *group,
    const char *code
);

const uint8_t *qj_mobile_phrase_editor_json(
    QjMobileHandle *handle,
    uint32_t index_plus_one,
    size_t *out_len
);

void qj_mobile_set_cloud_bridge(
    QjMobileHandle *handle,
    const char *base_url,
    const char *model,
    uint8_t predict_enabled,
    uint8_t gloss_enabled
);

void qj_mobile_set_metered(QjMobileHandle *handle, uint8_t metered);

void qj_mobile_set_surrounding(
    QjMobileHandle *handle,
    const char *before,
    const char *after
);

uint8_t qj_mobile_prediction_active(const QjMobileHandle *handle);

const uint8_t *qj_mobile_take_prediction_request_json(
    QjMobileHandle *handle,
    size_t *out_len
);

uint8_t qj_mobile_push_prediction_response(
    QjMobileHandle *handle,
    uint64_t seq,
    uint16_t status,
    const char *response
);

const uint8_t *qj_mobile_take_gloss_request_json(
    QjMobileHandle *handle,
    uint32_t max_batch,
    size_t *out_len
);

uint32_t qj_mobile_push_gloss_response(
    QjMobileHandle *handle,
    uint64_t id,
    uint16_t status,
    const char *response
);

QjChatCall *qj_chat_translate(
    const char *base_url,
    const char *model,
    const char *text,
    const char *source,
    const char *target
);
QjChatCall *qj_chat_connection_test(const char *base_url, const char *model);
const char *qj_chat_request_json(const QjChatCall *call);
uint8_t qj_chat_feed(QjChatCall *call, uint16_t status, const char *response);
const char *qj_chat_result(const QjChatCall *call);
uint8_t qj_chat_failure(const QjChatCall *call);
void qj_chat_free(QjChatCall *call);

uint8_t qj_mobile_detect_otp(
    const char *text,
    char *out_code,
    size_t out_code_cap,
    uint8_t *out_contextual
);

float qj_mobile_extra_top_height_pt(const QjMobileHandle *handle);

uint8_t qj_mobile_has_top_bar(const QjMobileHandle *handle);

uint32_t qj_mobile_open_phrase_editor(
    QjMobileHandle *handle,
    uint32_t index_plus_one,
    const char *group
);

uint32_t qj_mobile_open_clip_editor(
    QjMobileHandle *handle,
    uint32_t index,
    const char *text
);

uint32_t qj_mobile_open_translate_bar(
    QjMobileHandle *handle,
    const char *source,
    const char *target
);

uint32_t qj_mobile_close_top_bar(
    QjMobileHandle *handle,
    uint8_t confirm_translate
);

uint8_t qj_mobile_set_translate_result(
    QjMobileHandle *handle,
    uint64_t seq,
    const char *translated
);

uint8_t qj_mobile_set_translate_error(
    QjMobileHandle *handle,
    uint64_t seq,
    const char *message
);

uint64_t qj_mobile_show_notice(
    QjMobileHandle *handle,
    const char *message,
    const char *action_id,
    uint64_t duration_ms,
    uint64_t now_ms
);

uint8_t qj_mobile_hide_notice(QjMobileHandle *handle);

uint8_t qj_mobile_has_notice(const QjMobileHandle *handle);

const uint8_t *qj_mobile_notice_text(
    QjMobileHandle *handle,
    size_t *out_len
);

uint64_t qj_mobile_show_otp(
    QjMobileHandle *handle,
    const char *code,
    uint64_t expires_in_ms,
    uint64_t now_ms
);

uint8_t qj_mobile_hide_otp(QjMobileHandle *handle);

uint64_t qj_mobile_trigger_sync_neon(
    QjMobileHandle *handle,
    const char *phase,
    uint64_t speed_bytes_per_sec,
    uint8_t animated,
    uint64_t now_ms
);

uint8_t qj_mobile_open_image_preview(
    QjMobileHandle *handle,
    const char *path
);

uint8_t qj_mobile_close_image_preview(QjMobileHandle *handle);

uint8_t qj_mobile_has_image_preview(const QjMobileHandle *handle);

uint32_t qj_mobile_clip_thumb_cache_count(const QjMobileHandle *handle);

#ifdef __cplusplus
}
#endif

#endif /* QINGJIAN_MOBILE_H */
