//! 设置：布局、方案、选项、手势、工具栏、字号、输入框上下文与通讯录。

use std::ffi::{CString, c_char};
use std::sync::OnceLock;

use crate::gesture::GestureConfig;
use crate::layout::{KeyboardMode, SplitConfig, SplitMode};

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 开关繁体输出。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_traditional(handle: *mut QjMobileHandle, enabled: u8) {
    ffi_guard("qj_mobile_set_traditional", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_traditional(enabled != 0);
    })
}

/// 切换键盘布局模式（`0` 全键盘 / `1` 九宫格 / `2` 数字 / `3` 十四键 / `4` 双拼 / `5` 五笔 / `6` 注音）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_mode(handle: *mut QjMobileHandle, mode: u8) -> u32 {
    ffi_guard("qj_mobile_set_mode", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let commands = handle.keyboard.set_mode(KeyboardMode::from_raw(mode));
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}

/// 从 JSON 同步输入选项（模糊音、学习语言、全半角标点、繁体字形等）；成功返回 `1`。
///
/// # Safety
/// `handle` 必须有效；`json` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_options_json(
    handle: *mut QjMobileHandle,
    json: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_set_options_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let Some(json) = (unsafe { c_str_opt(json) }) else {
            return 0;
        };
        u8::from(handle.keyboard.set_options_json(json).is_ok())
    })
}

/// 配置双拼方案、原始 preedit 显示与键帽声韵母提示。
///
/// # Safety
/// `handle` 必须有效；`scheme` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_shuangpin(
    handle: *mut QjMobileHandle,
    scheme: *const c_char,
    raw_preedit: u8,
    show_hints: u8,
) -> u32 {
    ffi_guard("qj_mobile_set_shuangpin", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let scheme = unsafe { c_str_opt(scheme) }.unwrap_or("xiaohe");
        let commands = handle
            .keyboard
            .set_shuangpin(scheme, raw_preedit != 0, show_hints != 0);
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}

/// 配置当前形码方案的混输与空码清屏。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_wubi(
    handle: *mut QjMobileHandle,
    mixed: u8,
    clear_on_empty: u8,
) -> u32 {
    ffi_guard("qj_mobile_set_wubi", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let commands = handle.keyboard.set_wubi(mixed != 0, clear_on_empty != 0);
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}

/// 配置形码方案（`wubi86` 或自定义方案 id）、混输与空码清屏。
///
/// # Safety
/// `handle` 必须有效；`scheme` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_code_scheme(
    handle: *mut QjMobileHandle,
    scheme: *const c_char,
    mixed: u8,
    clear_on_empty: u8,
) -> u32 {
    ffi_guard("qj_mobile_set_code_scheme", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let scheme = unsafe { c_str_opt(scheme) }.unwrap_or(qingjian_schemes::WUBI86);
        let commands = handle
            .keyboard
            .set_code_scheme(scheme, mixed != 0, clear_on_empty != 0);
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}

/// 配置英文模式下是否启用英文组句候选。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_english_candidates(
    handle: *mut QjMobileHandle,
    enabled: u8,
) {
    ffi_guard("qj_mobile_set_english_candidates", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_english_candidates(enabled != 0);
    })
}

/// 配置长按空格触发语音输入开关。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_voice_hold_space(handle: *mut QjMobileHandle, enabled: u8) {
    ffi_guard("qj_mobile_set_voice_hold_space", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let mut cfg = handle.keyboard.gesture_config();
        cfg.voice_hold_space = enabled != 0;
        handle.keyboard.set_gesture_config(cfg);
    })
}

/// 配置手势交互开关（上滑角标、删键上滑清空、空格横滑移光标、滑行输入）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_gesture_config(
    handle: *mut QjMobileHandle,
    flick_symbols: u8,
    flick_clear: u8,
    space_cursor: u8,
    swipe_input: u8,
) {
    ffi_guard("qj_mobile_set_gesture_config", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let prev = handle.keyboard.gesture_config();
        handle.keyboard.set_gesture_config(GestureConfig {
            flick_symbols: flick_symbols != 0,
            flick_clear: flick_clear != 0,
            space_cursor: space_cursor != 0,
            swipe_input: swipe_input != 0,
            ..prev
        });
    })
}

/// 配置删除键扩展手势开关（下滑删整行、左划/左拖删词与放回、中文逐字、英文逐字）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_delete_gestures(
    handle: *mut QjMobileHandle,
    flick_delete_line: u8,
    flick_delete_word: u8,
    by_char_chinese: u8,
    by_char_english: u8,
) {
    ffi_guard("qj_mobile_set_delete_gestures", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let mut cfg = handle.keyboard.gesture_config();
        cfg.flick_delete_line = flick_delete_line != 0;
        cfg.flick_delete_word = flick_delete_word != 0;
        cfg.flick_delete_by_char_chinese = by_char_chinese != 0;
        cfg.flick_delete_by_char_english = by_char_english != 0;
        handle.keyboard.set_gesture_config(cfg);
    })
}

/// 设置输入语言与配对语言（0=中文，1=English，2=日本語）及是否保留中文配对。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_language(
    handle: *mut QjMobileHandle,
    language: u8,
    partner: u8,
    keep_chinese: u8,
) -> u32 {
    ffi_guard("qj_mobile_set_language", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        handle.keyboard.set_keep_chinese(keep_chinese != 0);
        let commands = handle.keyboard.restore_languages(
            crate::InputLanguage::from_raw(language),
            crate::InputLanguage::from_raw(partner),
        );
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}

/// 配置非组句时 `z / x / c / v` 下滑编辑快捷手势开关（全选 / 剪切 / 复制 / 粘贴，#948）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_flick_down_edit(handle: *mut QjMobileHandle, enabled: u8) {
    ffi_guard("qj_mobile_set_flick_down_edit", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let mut cfg = handle.keyboard.gesture_config();
        cfg.flick_down_edit = enabled != 0;
        handle.keyboard.set_gesture_config(cfg);
    })
}

/// 切换面板常用手排布（0=标准，1=左手便捷，2=右手便捷）与长按出大写偏好。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_layout_prefs(
    handle: *mut QjMobileHandle,
    thumb_side: u8,
    long_press_upper: u8,
) {
    ffi_guard("qj_mobile_set_layout_prefs", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle
            .keyboard
            .set_thumb_side(crate::ThumbSide::from_u8(thumb_side));
        let mut cfg = handle.keyboard.gesture_config();
        cfg.long_press_upper = long_press_upper != 0;
        handle.keyboard.set_gesture_config(cfg);
    })
}

/// 开关全键盘空格右侧的句号键（#1370）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_show_period_key(handle: *mut QjMobileHandle, enabled: u8) {
    ffi_guard("qj_mobile_set_show_period_key", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_show_period_key(enabled != 0);
    })
}

/// 配置分体键盘（`mode`: 0=关闭 / 1=自动 / 2=始终，`duplicate_keys`: 重复 G/V，`gap_percent`: 50..=150）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_split_config(
    handle: *mut QjMobileHandle,
    mode: u8,
    duplicate_keys: u8,
    gap_percent: u16,
) {
    ffi_guard("qj_mobile_set_split_config", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_split_config(SplitConfig {
            mode: SplitMode::from_u8(mode),
            duplicate_keys: duplicate_keys != 0,
            gap_percent,
        });
    })
}

/// 设置自定义工具栏 CSV（传空指针恢复默认）。
///
/// # Safety
/// `handle` 必须有效；`csv` 若非空必须为有效 NUL 结尾 UTF-8 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_toolbar_csv(
    handle: *mut QjMobileHandle,
    csv: *const c_char,
) {
    ffi_guard("qj_mobile_set_toolbar_csv", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let parsed = unsafe { c_str_opt(csv) };
        handle.keyboard.set_toolbar_csv(parsed);
    })
}

/// 设置九宫格左侧自定义标点（JSON 数组或空白分隔，传空恢复默认，#1017）
/// 与符号面板「常用」自定义列表 / 固定顺序开关（#1198）。
///
/// # Safety
/// `handle` 必须有效；两个字符串指针若非空必须为有效 NUL 结尾 UTF-8 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_symbol_prefs(
    handle: *mut QjMobileHandle,
    nine_key_punct: *const c_char,
    common_symbols: *const c_char,
    pin_common_symbols: u8,
) {
    ffi_guard("qj_mobile_set_symbol_prefs", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let nk = crate::panel::parse_symbol_list(
            unsafe { c_str_opt(nine_key_punct) },
            crate::panel::MAX_NINE_KEY_PUNCT_ITEMS,
        );
        let common = crate::panel::parse_symbol_list(
            unsafe { c_str_opt(common_symbols) },
            crate::panel::MAX_COMMON_SYMBOL_ITEMS,
        );
        handle
            .keyboard
            .set_symbol_prefs(nk, common, pin_common_symbols != 0);
    })
}

/// 符号自定义页的缺省内容、快捷添加候选与上限（JSON，静态生命周期，无需释放）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_mobile_symbol_presets_json() -> *const c_char {
    static CACHE: OnceLock<CString> = OnceLock::new();
    CACHE
        .get_or_init(|| CString::new(crate::panel::symbol_presets_json()).unwrap_or_default())
        .as_ptr()
}

/// 同步功能面板就地开关状态（震动 / 气泡 / 全面屏适配 / 保留中文）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_quick_toggles(
    handle: *mut QjMobileHandle,
    haptic: u8,
    key_popup: u8,
    fullscreen_adapt: u8,
    keep_chinese: u8,
) {
    ffi_guard("qj_mobile_set_quick_toggles", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let game_keyboard = handle.keyboard.quick_toggles().game_keyboard;
        handle.keyboard.set_quick_toggles(crate::QuickToggles {
            haptic: haptic != 0,
            key_popup: key_popup != 0,
            fullscreen_adapt: fullscreen_adapt != 0,
            keep_chinese: keep_chinese != 0,
            game_keyboard,
        });
    })
}

/// 设置候选字号与键面字号缩放比例（0.75..=1.5）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_text_scales(
    handle: *mut QjMobileHandle,
    text_scale: f32,
    key_text_scale: f32,
) {
    ffi_guard("qj_mobile_set_text_scales", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_text_scales(text_scale, key_text_scale);
    })
}

/// 设置剪贴板保留上限条数。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_clipboard_limit(handle: *mut QjMobileHandle, limit: u32) {
    ffi_guard("qj_mobile_set_clipboard_limit", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_clipboard_limit(limit.max(1) as usize);
    })
}

/// 开关剪贴板代码语法高亮。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_code_highlight(handle: *mut QjMobileHandle, enabled: u8) {
    ffi_guard("qj_mobile_set_code_highlight", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_code_highlight(enabled != 0);
    })
}

/// 开关常用语「输入码」直通英文全键盘临时覆盖。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_code_input_mode(handle: *mut QjMobileHandle, enabled: u8) {
    ffi_guard("qj_mobile_set_code_input_mode", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_code_input_mode(enabled != 0);
    })
}

/// 开关输入统计与云联想（内联翻译条 / 编辑浮条打开时关，关闭时恢复）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_metered(handle: *mut QjMobileHandle, metered: u8) {
    ffi_guard("qj_mobile_set_metered", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_metered(metered != 0);
    })
}

/// 更新云联想光标前后文。
///
/// # Safety
/// `handle` 必须有效；`before`/`after` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_surrounding(
    handle: *mut QjMobileHandle,
    before: *const c_char,
    after: *const c_char,
) {
    ffi_guard("qj_mobile_set_surrounding", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let before = unsafe { c_str_opt(before) }.unwrap_or("").to_owned();
        let after = unsafe { c_str_opt(after) }.unwrap_or("").to_owned();
        handle.keyboard.set_surrounding(before, after);
    })
}

/// 同步输入框语义上下文（直通 / 网址邮箱半角标点 / 隐私不学习 / 数字框自动切数字页），不破坏用户持久化的 `MobileOptions`。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_input_context(
    handle: *mut QjMobileHandle,
    direct_input: u8,
    plain_punctuation: u8,
    private_input: u8,
    numbers: u8,
) {
    ffi_guard("qj_mobile_set_input_context", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        handle.keyboard.set_input_context(
            direct_input != 0,
            plain_punctuation != 0,
            private_input != 0,
            numbers != 0,
        );
    })
}

/// 同步输入框是否存在选区（控制编辑板复制/剪切按钮高亮态），有视觉变化返回非 0。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_has_selection(
    handle: *mut QjMobileHandle,
    has_selection: u8,
) -> u8 {
    ffi_guard("qj_mobile_set_has_selection", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        u8::from(handle.keyboard.set_has_selection(has_selection != 0))
    })
}

/// 同步系统通讯录 JSON 到输入引擎，返回收进来的名字数，解析失败返回 -1。
///
/// # Safety
/// `handle` 必须有效；`json` 若非空必须为有效 NUL 结尾 UTF-8 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_contacts_json(
    handle: *mut QjMobileHandle,
    json: *const c_char,
) -> i32 {
    ffi_guard("qj_mobile_set_contacts_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return -1;
        };
        let Some(json) = (unsafe { c_str_opt(json) }) else {
            return -1;
        };
        handle.keyboard.set_contacts_json(json)
    })
}

/// 同步系统通讯录 JSON 到输入引擎（支持控制是否补全电话/邮箱详情），返回收进来的名字数，无效返回 -1。
///
/// # Safety
/// `handle` 必须有效；`json` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_contacts_with_details(
    handle: *mut QjMobileHandle,
    json: *const c_char,
    details: u8,
) -> i32 {
    ffi_guard("qj_mobile_set_contacts_with_details", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return -1;
        };
        let Some(json) = (unsafe { c_str_opt(json) }) else {
            return -1;
        };
        handle
            .keyboard
            .set_contacts_json_with_details(json, details != 0)
    })
}
