// qingjian Rust 内核的 NAPI 封装：把 libqingjian_ohos.so 的 C ABI（apps/ohos/core/src/out.rs）
// 包成 ArkTS 可调的出口。约定与安卓一致：句柄只在主线程用；Rust 侧已拦 panic，失败返回 null，
// 这里转成 undefined，壳当空帧处理；Rust 返回的字符串用完由 qj_free 归还。

#include "napi/native_api.h"

#include <cstdint>
#include <string>

extern "C" {
const char *qj_version();
int64_t qj_create(const char *data_dir, const char *user_dir);
void qj_destroy(int64_t handle);
char *qj_push(int64_t handle, const char *key);
char *qj_backspace(int64_t handle, int repeat);
char *qj_select(int64_t handle, int64_t index);
char *qj_select_translation(int64_t handle, int64_t index, int64_t sense);
char *qj_forget(int64_t handle, int64_t index);
char *qj_toggle_single_chars(int64_t handle);
char *qj_move_caret(int64_t handle, int64_t index);
char *qj_space(int64_t handle);
char *qj_commit_raw(int64_t handle);
char *qj_cleared(int64_t handle, const char *text);
char *qj_clear(int64_t handle);
char *qj_reset(int64_t handle);
char *qj_set_nine_key(int64_t handle, int on);
char *qj_set_traditional(int64_t handle, int on);
int qj_has_offer(int64_t handle);
int qj_has_follow_ups(int64_t handle);
void qj_set_appearance(int64_t handle, const char *theme, float text_scale);
char *qj_render_strip(int64_t handle, int highlighted, float scale, int dark, int visible_width);
int qj_copy_strip(int64_t handle, void *buf, int len);
char *qj_keyboard_palette(const char *theme, int dark);
void qj_free(char *ptr);

// M3：方案、选项、手势
char *qj_set_options(int64_t handle, const char *options);
char *qj_pin(int64_t handle, const char *alternative);
char *qj_complete(int64_t handle, const char *before_cursor);
char *qj_set_english_mode(int64_t handle, int on);
char *qj_set_zhuyin(int64_t handle, int on);
char *qj_set_shuangpin(int64_t handle, const char *scheme, int raw_preedit);
char *qj_set_wubi(int64_t handle, int on, int mixed);
char *qj_set_japanese(int64_t handle, int on);
char *qj_punctuate(int64_t handle, int codepoint);
char *qj_pair_punctuation(int64_t handle, const char *text, int english);
char *qj_pair_backspace(int64_t handle);
void qj_set_private(int64_t handle, int private_input);
char *qj_swipe(int64_t handle, const char *input);
char *qj_decode_swipe(int64_t handle, const char *input);
int qj_set_contacts(int64_t handle, const char *contacts, int details);
int qj_expression_char(int codepoint);
int qj_may_end_calculation(int codepoint);
// M4：面板、剪贴板、常用语
char *qj_panel_catalog();
char *qj_skin_tones(const char *text);
char *qj_panel_common(const char *user_dir, const char *group);
void qj_record_panel_use(const char *user_dir, const char *item);
char *qj_clipboard(const char *user_dir, const char *request, int max);
char *qj_phrases(const char *user_dir, const char *request);
char *qj_phrase_rules();
char *qj_text_pieces(int64_t handle, const char *text);
void qj_reload_phrases(int64_t handle, const char *user_dir);
char *qj_code_view(const char *text);
// M5：store（设置应用页面数据）
char *qj_usage_stats(const char *user_dir);
char *qj_stats_detail(const char *data_dir, const char *user_dir, const char *language);
char *qj_vocabulary(const char *data_dir, const char *user_dir, const char *request);
char *qj_dictionaries(const char *data_dir, const char *user_dir, const char *request);
char *qj_learning_files(const char *user_dir);
int qj_clear_learning(const char *user_dir, int habits, int vocabulary);
char *qj_setting_choices();
char *qj_shuangpin_choices();
char *qj_shuangpin_keycaps(const char *scheme);
char *qj_themes();
// M6：云端与语音
int qj_set_cloud(int64_t handle, const char *settings);
int qj_set_gloss_fill(int64_t handle, const char *settings);
int qj_translate(int64_t handle, const char *text);
char *qj_poll_translation(int64_t handle);
void qj_cancel_translation(int64_t handle);
void qj_set_metered(int64_t handle, int metered);
char *qj_cloud_test(const char *settings);
void qj_set_surrounding(int64_t handle, const char *before, const char *after);
char *qj_poll_prediction(int64_t handle);
int64_t qj_create_translation(const char *data_dir, const char *user_dir, const char *language);
char *qj_commit_voice(int64_t handle, const char *text);
int qj_voice_available(int64_t handle);
void qj_voice_start(int64_t handle, int sample_rate);
void qj_voice_feed(int64_t handle, const int16_t *samples, int len);
void qj_voice_finish(int64_t handle);
void qj_voice_cancel(int64_t handle);
char *qj_poll_voice(int64_t handle);
void qj_set_voice(int64_t handle, const char *settings);
char *qj_voice_test(const char *settings);
// M7：手写识别
int qj_handwrite_available(int64_t handle);
int qj_handwrite_load(int64_t handle, const char *model_dir);
char *qj_handwrite_recognize(int64_t handle, const char *strokes);
char *qj_handwrite_clear(int64_t handle);
}

namespace {

// 把 Rust 返回的 JSON 字符串转成 JS 字符串并归还内存；null 转成 undefined。
napi_value MakeFrame(napi_env env, char *json) {
    napi_value result;
    if (json == nullptr) {
        napi_get_undefined(env, &result);
        return result;
    }
    napi_create_string_utf8(env, json, NAPI_AUTO_LENGTH, &result);
    qj_free(json);
    return result;
}

napi_value GetVersion(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value result;
    napi_create_string_utf8(env, qj_version(), NAPI_AUTO_LENGTH, &result);
    return result;
}

// 取前 count 个参数；参数不够的位保持 nullptr。
bool GetArgs(napi_env env, napi_callback_info info, size_t count, napi_value *args) {
    size_t argc = count;
    if (napi_get_cb_info(env, info, &argc, args, nullptr, nullptr) != napi_ok) {
        return false;
    }
    return argc >= count;
}

bool GetString(napi_env env, napi_value value, std::string *out) {
    size_t size = 0;
    if (value == nullptr || napi_get_value_string_utf8(env, value, nullptr, 0, &size) != napi_ok) {
        return false;
    }
    out->resize(size + 1);
    size_t written = 0;
    if (napi_get_value_string_utf8(env, value, &(*out)[0], out->size(), &written) != napi_ok) {
        return false;
    }
    out->resize(written);
    return true;
}

bool GetHandle(napi_env env, napi_value value, int64_t *out) {
    return value != nullptr && napi_get_value_int64(env, value, out) == napi_ok;
}

napi_value GetUndefined(napi_env env) {
    napi_value result;
    napi_get_undefined(env, &result);
    return result;
}

napi_value Create(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    if (!GetArgs(env, info, 2, args)) {
        return GetUndefined(env);
    }
    std::string data_dir;
    std::string user_dir;
    if (!GetString(env, args[0], &data_dir) || !GetString(env, args[1], &user_dir)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_create_int64(env, qj_create(data_dir.c_str(), user_dir.c_str()), &result);
    return result;
}

napi_value Destroy(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (GetArgs(env, info, 1, args) && GetHandle(env, args[0], &handle)) {
        qj_destroy(handle);
    }
    return GetUndefined(env);
}

// 只带句柄的操作：space / commitRaw / clear / reset。
napi_value SessionOp(napi_env env, napi_callback_info info,
                     char *(*operate)(int64_t)) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(handle));
}

napi_value Push(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string key;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &key)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_push(handle, key.c_str()));
}

napi_value Backspace(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    bool repeat = false;
    napi_valuetype type = napi_undefined;
    if (napi_typeof(env, args[1], &type) == napi_ok && type == napi_boolean &&
        napi_get_value_bool(env, args[1], &repeat) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_backspace(handle, repeat ? 1 : 0));
}

napi_value Select(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    int64_t index = -1;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_value_int64(env, args[1], &index) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_select(handle, index));
}

napi_value SelectTranslation(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    int64_t index = -1;
    int64_t sense = -1;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_value_int64(env, args[1], &index) != napi_ok ||
        napi_get_value_int64(env, args[2], &sense) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_select_translation(handle, index, sense));
}

napi_value Forget(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    int64_t index = -1;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_value_int64(env, args[1], &index) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_forget(handle, index));
}

napi_value ToggleSingleChars(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_toggle_single_chars(handle));
}

napi_value MoveCaret(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    int64_t index = -1;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_value_int64(env, args[1], &index) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_move_caret(handle, index));
}

napi_value Cleared(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string text;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &text)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_cleared(handle, text.c_str()));
}

// 只带句柄加一个开关的操作：setNineKey / setTraditional。
napi_value SetSwitch(napi_env env, napi_callback_info info,
                     char *(*operate)(int64_t, int)) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    bool on = false;
    napi_valuetype type = napi_undefined;
    if (napi_typeof(env, args[1], &type) == napi_ok && type == napi_boolean &&
        napi_get_value_bool(env, args[1], &on) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(handle, on ? 1 : 0));
}

napi_value SetNineKey(napi_env env, napi_callback_info info) {
    return SetSwitch(env, info, qj_set_nine_key);
}

napi_value SetTraditional(napi_env env, napi_callback_info info) {
    return SetSwitch(env, info, qj_set_traditional);
}

napi_value SetAppearance(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    std::string theme;
    double text_scale = 1.0;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &theme) ||
        napi_get_value_double(env, args[2], &text_scale) != napi_ok) {
        return GetUndefined(env);
    }
    qj_set_appearance(handle, theme.c_str(), static_cast<float>(text_scale));
    return GetUndefined(env);
}

napi_value RenderStrip(napi_env env, napi_callback_info info) {
    napi_value args[5] = {nullptr};
    int64_t handle = 0;
    double highlighted = -1;
    double scale = 1.0;
    bool dark = false;
    double visible_width = 0;
    if (!GetArgs(env, info, 5, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_value_double(env, args[1], &highlighted) != napi_ok ||
        napi_get_value_double(env, args[2], &scale) != napi_ok ||
        napi_get_value_bool(env, args[3], &dark) != napi_ok ||
        napi_get_value_double(env, args[4], &visible_width) != napi_ok) {
        return GetUndefined(env);
    }
    char *json = qj_render_strip(handle, static_cast<int>(highlighted),
                                 static_cast<float>(scale), dark ? 1 : 0,
                                 static_cast<int>(visible_width));
    return MakeFrame(env, json);
}

napi_value CopyStrip(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    void *data = nullptr;
    size_t length = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_arraybuffer_info(env, args[1], &data, &length) != napi_ok) {
        napi_value result;
        napi_get_boolean(env, false, &result);
        return result;
    }
    if (length > INT32_MAX) {
        length = INT32_MAX;
    }
    napi_value result;
    napi_get_boolean(env, qj_copy_strip(handle, data, static_cast<int>(length)) != 0, &result);
    return result;
}

napi_value HasOffer(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    napi_value result;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        napi_get_boolean(env, false, &result);
        return result;
    }
    napi_get_boolean(env, qj_has_offer(handle) != 0, &result);
    return result;
}

napi_value HasFollowUps(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    napi_value result;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        napi_get_boolean(env, false, &result);
        return result;
    }
    napi_get_boolean(env, qj_has_follow_ups(handle) != 0, &result);
    return result;
}

napi_value KeyboardPalette(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    std::string theme;
    bool dark = false;
    if (!GetArgs(env, info, 2, args) || !GetString(env, args[0], &theme)) {
        return GetUndefined(env);
    }
    napi_valuetype type = napi_undefined;
    if (napi_typeof(env, args[1], &type) == napi_ok && type == napi_boolean &&
        napi_get_value_bool(env, args[1], &dark) != napi_ok) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_keyboard_palette(theme.c_str(), dark ? 1 : 0));
}

napi_value Space(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_space);
}

napi_value CommitRaw(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_commit_raw);
}

napi_value Clear(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_clear);
}

napi_value Reset(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_reset);
}

// ---------- 以下为 M3–M6 出口的封装 ----------
// 通用形状：句柄 + 若干参数；字符串 / JSON 出口 null → undefined，整型出口按返回值。

bool GetBool(napi_env env, napi_value value, bool *out) {
    napi_valuetype type = napi_undefined;
    return value != nullptr && napi_typeof(env, value, &type) == napi_ok && type == napi_boolean &&
           napi_get_value_bool(env, value, out) == napi_ok;
}

bool GetInt32(napi_env env, napi_value value, int32_t *out) {
    return value != nullptr && napi_get_value_int32(env, value, out) == napi_ok;
}

// 参数可能是 undefined / null（云端配置未填时交 null）：有值返回 true 并带出字符串。
bool GetOptString(napi_env env, napi_value value, bool *has, std::string *out) {
    if (value == nullptr) {
        *has = false;
        return true;
    }
    napi_valuetype type = napi_undefined;
    if (napi_typeof(env, value, &type) != napi_ok) {
        return false;
    }
    if (type == napi_undefined || type == napi_null) {
        *has = false;
        return true;
    }
    *has = true;
    return GetString(env, value, out);
}

// 只带句柄、无返回的操作（cancelTranslation / voiceFinish / voiceCancel）。
napi_value VoidHandleOp(napi_env env, napi_callback_info info, void (*operate)(int64_t)) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    operate(handle);
    return GetUndefined(env);
}

// 句柄 + 一个字符串 / JSON（setOptions / pin / complete / swipe / commitVoice）。
napi_value FrameStrOp(napi_env env, napi_callback_info info, char *(*operate)(int64_t, const char *)) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string value;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &value)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(handle, value.c_str()));
}

// 句柄 + 字符串 + 开关（setShuangpin）。
napi_value FrameStrBoolOp(napi_env env, napi_callback_info info,
                          char *(*operate)(int64_t, const char *, int)) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    std::string value;
    bool on = false;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &value) || !GetBool(env, args[2], &on)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(handle, value.c_str(), on ? 1 : 0));
}

// 句柄 + 两个开关（setWubi）。
napi_value FrameBoolBoolOp(napi_env env, napi_callback_info info,
                           char *(*operate)(int64_t, int, int)) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    bool a = false;
    bool b = false;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        !GetBool(env, args[1], &a) || !GetBool(env, args[2], &b)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(handle, a ? 1 : 0, b ? 1 : 0));
}

// 句柄 + 一个开关，无返回（setPrivate / setMetered / voiceStart）。
napi_value VoidIntOp(napi_env env, napi_callback_info info, void (*operate)(int64_t, int)) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    bool on = false;
    if (!GetBool(env, args[1], &on)) {
        return GetUndefined(env);
    }
    operate(handle, on ? 1 : 0);
    return GetUndefined(env);
}

// 句柄 + 可空字符串，回布尔（setCloud / setGlossFill）。
napi_value BoolOptStrOp(napi_env env, napi_callback_info info, int (*operate)(int64_t, const char *)) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    bool has = false;
    std::string value;
    if (!GetOptString(env, args[1], &has, &value)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_get_boolean(env, operate(handle, has ? value.c_str() : nullptr) != 0, &result);
    return result;
}

// 句柄 + 可空字符串，无返回（setVoice）。
napi_value VoidOptStrOp(napi_env env, napi_callback_info info, void (*operate)(int64_t, const char *)) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    bool has = false;
    std::string value;
    if (!GetOptString(env, args[1], &has, &value)) {
        return GetUndefined(env);
    }
    operate(handle, has ? value.c_str() : nullptr);
    return GetUndefined(env);
}

// 一个字符串进、一个 JSON 出（skinTones / codeView / shuangpinKeycaps / usageStats / learningFiles / cloudTest / voiceTest）。
napi_value StrJsonFn(napi_env env, napi_callback_info info, char *(*operate)(const char *)) {
    napi_value args[1] = {nullptr};
    std::string value;
    if (!GetArgs(env, info, 1, args) || !GetString(env, args[0], &value)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(value.c_str()));
}

// 两个字符串进、一个 JSON 出（panelCommon）。
napi_value Str2JsonFn(napi_env env, napi_callback_info info, char *(*operate)(const char *, const char *)) {
    napi_value args[2] = {nullptr};
    std::string a;
    std::string b;
    if (!GetArgs(env, info, 2, args) || !GetString(env, args[0], &a) ||
        !GetString(env, args[1], &b)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(a.c_str(), b.c_str()));
}

// 三个字符串进、一个 JSON 出（statsDetail / vocabulary / dictionaries / createTranslation 之外的 store 读取）。
napi_value Str3JsonFn(napi_env env, napi_callback_info info,
                      char *(*operate)(const char *, const char *, const char *)) {
    napi_value args[3] = {nullptr};
    std::string a;
    std::string b;
    std::string c;
    if (!GetArgs(env, info, 3, args) || !GetString(env, args[0], &a) ||
        !GetString(env, args[1], &b) || !GetString(env, args[2], &c)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(a.c_str(), b.c_str(), c.c_str()));
}

// 两个字符串加一个整数进、一个 JSON 出（clipboard）。
napi_value Str2IntJsonFn(napi_env env, napi_callback_info info,
                         char *(*operate)(const char *, const char *, int)) {
    napi_value args[3] = {nullptr};
    std::string a;
    std::string b;
    int32_t n = 0;
    if (!GetArgs(env, info, 3, args) || !GetString(env, args[0], &a) ||
        !GetString(env, args[1], &b) || !GetInt32(env, args[2], &n)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, operate(a.c_str(), b.c_str(), n));
}

// 无参 JSON 出（panelCatalog / phraseRules / settingChoices / shuangpinChoices）。
napi_value JsonFn(napi_env env, napi_callback_info info, char *(*operate)()) {
    (void)info;
    return MakeFrame(env, operate());
}

// 两个字符串进、无返回（recordPanelUse）。
napi_value VoidStr2Fn(napi_env env, napi_callback_info info, void (*operate)(const char *, const char *)) {
    napi_value args[2] = {nullptr};
    std::string a;
    std::string b;
    if (!GetArgs(env, info, 2, args) || !GetString(env, args[0], &a) ||
        !GetString(env, args[1], &b)) {
        return GetUndefined(env);
    }
    operate(a.c_str(), b.c_str());
    return GetUndefined(env);
}

// 一个字符码点进、一个字符码点出（expressionChar）。
napi_value CodeFn(napi_env env, napi_callback_info info, int (*operate)(int)) {
    napi_value args[1] = {nullptr};
    int32_t code = 0;
    if (!GetArgs(env, info, 1, args) || !GetInt32(env, args[0], &code)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_create_int32(env, operate(code), &result);
    return result;
}

napi_value SetOptions(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_set_options);
}

napi_value Pin(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_pin);
}

napi_value Complete(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_complete);
}

napi_value SetEnglishMode(napi_env env, napi_callback_info info) {
    return SetSwitch(env, info, qj_set_english_mode);
}

napi_value SetZhuyin(napi_env env, napi_callback_info info) {
    return SetSwitch(env, info, qj_set_zhuyin);
}

napi_value SetShuangpin(napi_env env, napi_callback_info info) {
    return FrameStrBoolOp(env, info, qj_set_shuangpin);
}

napi_value SetWubi(napi_env env, napi_callback_info info) {
    return FrameBoolBoolOp(env, info, qj_set_wubi);
}

napi_value SetJapanese(napi_env env, napi_callback_info info) {
    return SetSwitch(env, info, qj_set_japanese);
}

napi_value Punctuate(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    int32_t code = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetInt32(env, args[1], &code)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_punctuate(handle, code));
}

napi_value PairPunctuation(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    std::string text;
    bool english = false;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &text) || !GetBool(env, args[2], &english)) {
        return GetUndefined(env);
    }
    return MakeFrame(env, qj_pair_punctuation(handle, text.c_str(), english ? 1 : 0));
}

napi_value PairBackspace(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_pair_backspace);
}

napi_value SetPrivate(napi_env env, napi_callback_info info) {
    return VoidIntOp(env, info, qj_set_private);
}

napi_value Swipe(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_swipe);
}

napi_value DecodeSwipe(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_decode_swipe);
}

napi_value SetContacts(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    std::string contacts;
    bool details = false;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &contacts) || !GetBool(env, args[2], &details)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_create_int32(env, qj_set_contacts(handle, contacts.c_str(), details ? 1 : 0), &result);
    return result;
}

napi_value ExpressionChar(napi_env env, napi_callback_info info) {
    return CodeFn(env, info, qj_expression_char);
}

napi_value MayEndCalculation(napi_env env, napi_callback_info info) {
    // 返回布尔
    napi_value args[1] = {nullptr};
    int32_t code = 0;
    if (!GetArgs(env, info, 1, args) || !GetInt32(env, args[0], &code)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_get_boolean(env, qj_may_end_calculation(code) != 0, &result);
    return result;
}

napi_value PanelCatalog(napi_env env, napi_callback_info info) {
    return JsonFn(env, info, qj_panel_catalog);
}

napi_value SkinTones(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_skin_tones);
}

napi_value PanelCommon(napi_env env, napi_callback_info info) {
    return Str2JsonFn(env, info, qj_panel_common);
}

napi_value RecordPanelUse(napi_env env, napi_callback_info info) {
    return VoidStr2Fn(env, info, qj_record_panel_use);
}

napi_value Clipboard(napi_env env, napi_callback_info info) {
    return Str2IntJsonFn(env, info, qj_clipboard);
}

napi_value Phrases(napi_env env, napi_callback_info info) {
    return Str2JsonFn(env, info, qj_phrases);
}

napi_value PhraseRules(napi_env env, napi_callback_info info) {
    return JsonFn(env, info, qj_phrase_rules);
}

napi_value TextPieces(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_text_pieces);
}

napi_value ReloadPhrases(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string dir;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &dir)) {
        return GetUndefined(env);
    }
    qj_reload_phrases(handle, dir.c_str());
    return GetUndefined(env);
}

napi_value CodeView(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_code_view);
}

napi_value UsageStats(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_usage_stats);
}

napi_value StatsDetail(napi_env env, napi_callback_info info) {
    return Str3JsonFn(env, info, qj_stats_detail);
}

napi_value Vocabulary(napi_env env, napi_callback_info info) {
    return Str3JsonFn(env, info, qj_vocabulary);
}

napi_value Dictionaries(napi_env env, napi_callback_info info) {
    return Str3JsonFn(env, info, qj_dictionaries);
}

napi_value LearningFiles(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_learning_files);
}

napi_value ClearLearning(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    std::string dir;
    bool habits = false;
    bool vocabulary = false;
    if (!GetArgs(env, info, 3, args) || !GetString(env, args[0], &dir) ||
        !GetBool(env, args[1], &habits) || !GetBool(env, args[2], &vocabulary)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_create_int32(env,
        qj_clear_learning(dir.c_str(), habits ? 1 : 0, vocabulary ? 1 : 0), &result);
    return result;
}

napi_value SettingChoices(napi_env env, napi_callback_info info) {
    return JsonFn(env, info, qj_setting_choices);
}

napi_value ShuangpinChoices(napi_env env, napi_callback_info info) {
    return JsonFn(env, info, qj_shuangpin_choices);
}

napi_value ShuangpinKeycaps(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_shuangpin_keycaps);
}

napi_value Themes(napi_env env, napi_callback_info info) {
    return JsonFn(env, info, qj_themes);
}

napi_value SetCloud(napi_env env, napi_callback_info info) {
    return BoolOptStrOp(env, info, qj_set_cloud);
}

napi_value SetGlossFill(napi_env env, napi_callback_info info) {
    return BoolOptStrOp(env, info, qj_set_gloss_fill);
}

napi_value Translate(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string text;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &text)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_get_boolean(env, qj_translate(handle, text.c_str()) != 0, &result);
    return result;
}

napi_value PollTranslation(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_poll_translation);
}

napi_value CancelTranslation(napi_env env, napi_callback_info info) {
    return VoidHandleOp(env, info, qj_cancel_translation);
}

napi_value SetMetered(napi_env env, napi_callback_info info) {
    return VoidIntOp(env, info, qj_set_metered);
}

napi_value CloudTest(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_cloud_test);
}

napi_value SetSurrounding(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    int64_t handle = 0;
    std::string before;
    std::string after;
    if (!GetArgs(env, info, 3, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &before) || !GetString(env, args[2], &after)) {
        return GetUndefined(env);
    }
    qj_set_surrounding(handle, before.c_str(), after.c_str());
    return GetUndefined(env);
}

napi_value PollPrediction(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_poll_prediction);
}

napi_value CreateTranslation(napi_env env, napi_callback_info info) {
    napi_value args[3] = {nullptr};
    std::string data_dir;
    std::string user_dir;
    std::string language;
    if (!GetArgs(env, info, 3, args) || !GetString(env, args[0], &data_dir) ||
        !GetString(env, args[1], &user_dir) || !GetString(env, args[2], &language)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_create_int64(env,
        qj_create_translation(data_dir.c_str(), user_dir.c_str(), language.c_str()), &result);
    return result;
}

napi_value CommitVoice(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_commit_voice);
}

napi_value VoiceAvailable(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        return GetUndefined(env);
    }
    napi_value result;
    napi_get_boolean(env, qj_voice_available(handle) != 0, &result);
    return result;
}

napi_value VoiceStart(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    int32_t rate = 16000;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetInt32(env, args[1], &rate)) {
        return GetUndefined(env);
    }
    qj_voice_start(handle, rate);
    return GetUndefined(env);
}

napi_value VoiceFeed(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    void *data = nullptr;
    size_t length = 0;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        napi_get_arraybuffer_info(env, args[1], &data, &length) != napi_ok) {
        return GetUndefined(env);
    }
    if (length / 2 > INT32_MAX) {
        length = static_cast<size_t>(INT32_MAX) * 2;
    }
    qj_voice_feed(handle, reinterpret_cast<const int16_t *>(data), static_cast<int>(length / 2));
    return GetUndefined(env);
}

napi_value VoiceFinish(napi_env env, napi_callback_info info) {
    return VoidHandleOp(env, info, qj_voice_finish);
}

napi_value VoiceCancel(napi_env env, napi_callback_info info) {
    return VoidHandleOp(env, info, qj_voice_cancel);
}

napi_value PollVoice(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_poll_voice);
}

napi_value SetVoice(napi_env env, napi_callback_info info) {
    return VoidOptStrOp(env, info, qj_set_voice);
}

napi_value VoiceTest(napi_env env, napi_callback_info info) {
    return StrJsonFn(env, info, qj_voice_test);
}

// ---------- M7：手写识别 ----------

napi_value HandwriteAvailable(napi_env env, napi_callback_info info) {
    napi_value args[1] = {nullptr};
    int64_t handle = 0;
    if (!GetArgs(env, info, 1, args) || !GetHandle(env, args[0], &handle)) {
        napi_value result;
        napi_get_boolean(env, false, &result);
        return result;
    }
    napi_value result;
    napi_get_boolean(env, qj_handwrite_available(handle) != 0, &result);
    return result;
}

napi_value HandwriteLoad(napi_env env, napi_callback_info info) {
    napi_value args[2] = {nullptr};
    int64_t handle = 0;
    std::string dir;
    if (!GetArgs(env, info, 2, args) || !GetHandle(env, args[0], &handle) ||
        !GetString(env, args[1], &dir)) {
        napi_value result;
        napi_get_boolean(env, false, &result);
        return result;
    }
    napi_value result;
    napi_get_boolean(env, qj_handwrite_load(handle, dir.c_str()) != 0, &result);
    return result;
}

napi_value HandwriteRecognize(napi_env env, napi_callback_info info) {
    return FrameStrOp(env, info, qj_handwrite_recognize);
}

napi_value HandwriteClear(napi_env env, napi_callback_info info) {
    return SessionOp(env, info, qj_handwrite_clear);
}

EXTERN_C_START
napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, GetVersion, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"create", nullptr, Create, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"destroy", nullptr, Destroy, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"push", nullptr, Push, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"backspace", nullptr, Backspace, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"select", nullptr, Select, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"selectTranslation", nullptr, SelectTranslation, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"forget", nullptr, Forget, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"toggleSingleChars", nullptr, ToggleSingleChars, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"moveCaret", nullptr, MoveCaret, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"space", nullptr, Space, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"commitRaw", nullptr, CommitRaw, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"cleared", nullptr, Cleared, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"clear", nullptr, Clear, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"reset", nullptr, Reset, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setNineKey", nullptr, SetNineKey, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setTraditional", nullptr, SetTraditional, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"hasOffer", nullptr, HasOffer, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"hasFollowUps", nullptr, HasFollowUps, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setAppearance", nullptr, SetAppearance, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"renderStrip", nullptr, RenderStrip, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"copyStrip", nullptr, CopyStrip, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"keyboardPalette", nullptr, KeyboardPalette, nullptr, nullptr, nullptr, napi_default, nullptr},
        // M3：方案、选项、手势
        {"setOptions", nullptr, SetOptions, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pin", nullptr, Pin, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"complete", nullptr, Complete, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setEnglishMode", nullptr, SetEnglishMode, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setZhuyin", nullptr, SetZhuyin, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setShuangpin", nullptr, SetShuangpin, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setWubi", nullptr, SetWubi, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setJapanese", nullptr, SetJapanese, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"punctuate", nullptr, Punctuate, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pairPunctuation", nullptr, PairPunctuation, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pairBackspace", nullptr, PairBackspace, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setPrivate", nullptr, SetPrivate, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"swipe", nullptr, Swipe, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"decodeSwipe", nullptr, DecodeSwipe, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setContacts", nullptr, SetContacts, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"expressionChar", nullptr, ExpressionChar, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"mayEndCalculation", nullptr, MayEndCalculation, nullptr, nullptr, nullptr, napi_default, nullptr},
        // M4：面板、剪贴板、常用语
        {"panelCatalog", nullptr, PanelCatalog, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"skinTones", nullptr, SkinTones, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"panelCommon", nullptr, PanelCommon, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"recordPanelUse", nullptr, RecordPanelUse, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"clipboard", nullptr, Clipboard, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"phrases", nullptr, Phrases, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"phraseRules", nullptr, PhraseRules, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"textPieces", nullptr, TextPieces, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"reloadPhrases", nullptr, ReloadPhrases, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"codeView", nullptr, CodeView, nullptr, nullptr, nullptr, napi_default, nullptr},
        // M5：store
        {"usageStats", nullptr, UsageStats, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"statsDetail", nullptr, StatsDetail, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"vocabulary", nullptr, Vocabulary, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"dictionaries", nullptr, Dictionaries, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"learningFiles", nullptr, LearningFiles, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"clearLearning", nullptr, ClearLearning, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"settingChoices", nullptr, SettingChoices, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"shuangpinChoices", nullptr, ShuangpinChoices, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"shuangpinKeycaps", nullptr, ShuangpinKeycaps, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"themes", nullptr, Themes, nullptr, nullptr, nullptr, napi_default, nullptr},
        // M6：云端与语音
        {"setCloud", nullptr, SetCloud, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setGlossFill", nullptr, SetGlossFill, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"translate", nullptr, Translate, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pollTranslation", nullptr, PollTranslation, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"cancelTranslation", nullptr, CancelTranslation, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setMetered", nullptr, SetMetered, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"cloudTest", nullptr, CloudTest, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setSurrounding", nullptr, SetSurrounding, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pollPrediction", nullptr, PollPrediction, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"createTranslation", nullptr, CreateTranslation, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"commitVoice", nullptr, CommitVoice, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"voiceAvailable", nullptr, VoiceAvailable, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"voiceStart", nullptr, VoiceStart, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"voiceFeed", nullptr, VoiceFeed, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"voiceFinish", nullptr, VoiceFinish, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"voiceCancel", nullptr, VoiceCancel, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pollVoice", nullptr, PollVoice, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"setVoice", nullptr, SetVoice, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"voiceTest", nullptr, VoiceTest, nullptr, nullptr, nullptr, napi_default, nullptr},
        // M7：手写识别
        {"handwriteAvailable", nullptr, HandwriteAvailable, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"handwriteLoad", nullptr, HandwriteLoad, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"handwriteRecognize", nullptr, HandwriteRecognize, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"handwriteClear", nullptr, HandwriteClear, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module qingjianModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "entry",
    .nm_priv = static_cast<void *>(nullptr),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterEntryModule(void) {
    napi_module_register(&qingjianModule);
}

} // namespace
