//! 设置：布局、方案、选项、手势、工具栏、字号、输入框上下文与通讯录。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jfloat, jint, jlong};
use qingjian_mobile::{
    GestureConfig, InputLanguage, QuickToggles, SPLIT_GAP_PERCENT_MAX, SPLIT_GAP_PERCENT_MIN,
    SplitConfig, SplitMode,
};

use super::{mode_from_raw, with_handle};

/// 开关繁体输出。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetTraditional<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_traditional(enabled == JNI_TRUE);
    });
}

/// 切换键盘布局模式（`0` 全键盘 / `1` 九宫格 / `2` 数字 / `3` 十四键 / `4` 双拼 / `5` 五笔 / `6` 注音），返回是否产生了待执行宿主命令。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetMode<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    mode: jint,
) -> jboolean {
    let has_commands = with_handle(handle, |h| {
        let commands = h.keyboard.set_mode(mode_from_raw(mode));
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}

/// 同步输入选项 JSON（模糊音、学习语言、全半角标点、繁体字形、中英混输等）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetOptions<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    options_json: JString<'local>,
) -> jboolean {
    let Ok(json) = env.get_string(&options_json).map(String::from) else {
        return JNI_FALSE;
    };
    let ok = with_handle(handle, |h| match h.keyboard.set_options_json(&json) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "failed to parse mobile keyboard options JSON");
            false
        }
    })
    .unwrap_or(false);
    if ok { JNI_TRUE } else { JNI_FALSE }
}

/// 配置双拼方案、原始 preedit 显示与键帽声韵母提示。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetShuangpin<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    scheme: JString<'local>,
    raw_preedit: jboolean,
    show_hints: jboolean,
) -> jboolean {
    let Ok(scheme) = env.get_string(&scheme).map(String::from) else {
        return JNI_FALSE;
    };
    let has_commands = with_handle(handle, |h| {
        let commands =
            h.keyboard
                .set_shuangpin(&scheme, raw_preedit == JNI_TRUE, show_hints == JNI_TRUE);
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}

/// 配置当前形码方案的混输与空码清屏。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetWubi<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    mixed: jboolean,
    clear_on_empty: jboolean,
) -> jboolean {
    let has_commands = with_handle(handle, |h| {
        let commands = h
            .keyboard
            .set_wubi(mixed == JNI_TRUE, clear_on_empty == JNI_TRUE);
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}

/// 配置形码方案（`wubi86` 或自定义方案 id）、混输与空码清屏。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetCodeScheme<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    scheme: JString<'local>,
    mixed: jboolean,
    clear_on_empty: jboolean,
) -> jboolean {
    let Ok(scheme) = env.get_string(&scheme).map(String::from) else {
        return JNI_FALSE;
    };
    let has_commands = with_handle(handle, |h| {
        let commands =
            h.keyboard
                .set_code_scheme(&scheme, mixed == JNI_TRUE, clear_on_empty == JNI_TRUE);
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}

/// 配置英文模式下是否启用英文组句候选。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetEnglishCandidates<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_english_candidates(enabled == JNI_TRUE);
    });
}

/// 配置手势交互开关（上滑角标、删键上滑清空、空格横滑移光标、滑行输入）。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetGestureConfig<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    flick_symbols: jboolean,
    flick_clear: jboolean,
    space_cursor: jboolean,
    swipe_input: jboolean,
) {
    let _ = with_handle(handle, |h| {
        let prev = h.keyboard.gesture_config();
        h.keyboard.set_gesture_config(GestureConfig {
            flick_symbols: flick_symbols == JNI_TRUE,
            flick_clear: flick_clear == JNI_TRUE,
            space_cursor: space_cursor == JNI_TRUE,
            swipe_input: swipe_input == JNI_TRUE,
            ..prev
        });
    });
}

/// 配置删除键扩展手势开关（下滑删整行、左划/左拖删词与放回、中文逐字、英文逐字）。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetDeleteGestures<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    flick_delete_line: jboolean,
    flick_delete_word: jboolean,
    by_char_chinese: jboolean,
    by_char_english: jboolean,
) {
    let _ = with_handle(handle, |h| {
        let mut cfg = h.keyboard.gesture_config();
        cfg.flick_delete_line = flick_delete_line == JNI_TRUE;
        cfg.flick_delete_word = flick_delete_word == JNI_TRUE;
        cfg.flick_delete_by_char_chinese = by_char_chinese == JNI_TRUE;
        cfg.flick_delete_by_char_english = by_char_english == JNI_TRUE;
        h.keyboard.set_gesture_config(cfg);
    });
}

/// 同步当前输入语言、配对语言与「换语言时保留中文」开关，返回是否产生待执行宿主命令。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetLanguage<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    language: JString<'local>,
    partner: JString<'local>,
    keep_chinese: jboolean,
) -> jboolean {
    let lang = env
        .get_string(&language)
        .ok()
        .and_then(|s| InputLanguage::from_name(&String::from(s)))
        .unwrap_or(InputLanguage::Chinese);
    let part = env
        .get_string(&partner)
        .ok()
        .and_then(|s| InputLanguage::from_name(&String::from(s)))
        .unwrap_or(InputLanguage::English);
    let has_commands = with_handle(handle, |h| {
        h.keyboard.set_keep_chinese(keep_chinese == JNI_TRUE);
        let commands = h.keyboard.restore_languages(lang, part);
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}

/// 配置非组句时 `z / x / c / v` 下滑编辑快捷手势开关（全选 / 剪切 / 复制 / 粘贴，#948）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetFlickDownEdit<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        let mut cfg = h.keyboard.gesture_config();
        cfg.flick_down_edit = enabled == JNI_TRUE;
        h.keyboard.set_gesture_config(cfg);
    });
}

/// 同步面板常用手排布（0=标准，1=左手便捷，2=右手便捷）与「长按字母键默认出大写」偏好。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetLayoutPrefs<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    thumb_side: jint,
    long_press_upper: jboolean,
) {
    let _ = with_handle(handle, |h| {
        let side = u8::try_from(thumb_side).unwrap_or(0);
        h.keyboard
            .set_thumb_side(qingjian_mobile::ThumbSide::from_u8(side));
        let mut cfg = h.keyboard.gesture_config();
        cfg.long_press_upper = long_press_upper == JNI_TRUE;
        h.keyboard.set_gesture_config(cfg);
    });
}

/// 同步「空格旁显示句号键」偏好（#1370）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetShowPeriodKey<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_show_period_key(enabled == JNI_TRUE);
    });
}

/// 同步分离键盘配置（`mode`: 0=关闭 / 1=自动 / 2=始终，`duplicate_keys`: 重复 G/V，`gap_percent`: 50..=150）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetSplitConfig<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    mode: jint,
    duplicate_keys: jboolean,
    gap_percent: jint,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_split_config(SplitConfig {
            mode: SplitMode::from_u8(u8::try_from(mode).unwrap_or(1)),
            duplicate_keys: duplicate_keys == JNI_TRUE,
            gap_percent: gap_percent.clamp(
                i32::from(SPLIT_GAP_PERCENT_MIN),
                i32::from(SPLIT_GAP_PERCENT_MAX),
            ) as u16,
        });
    });
}

/// 临时抑制或恢复分离键盘（悬浮游戏键盘等窄容器场景，不改动持久化配置）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetSplitSuppressed<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    suppressed: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_split_suppressed(suppressed == JNI_TRUE);
    });
}

/// 同步自定义工具栏 CSV（传 null 使用默认工具栏）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetToolbar<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    csv: JString<'local>,
) {
    let parsed = if csv.is_null() {
        None
    } else {
        env.get_string(&csv).ok().map(String::from)
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.set_toolbar_csv(parsed.as_deref());
    });
}

/// 同步九宫格左侧自定义标点（#1017）与符号面板「常用」自定义列表/固定顺序开关（#1198）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetSymbolPrefs<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    nine_key_punct: JString<'local>,
    common_symbols: JString<'local>,
    pin_common_symbols: jboolean,
) {
    let nk_str = if nine_key_punct.is_null() {
        None
    } else {
        env.get_string(&nine_key_punct).ok().map(String::from)
    };
    let common_str = if common_symbols.is_null() {
        None
    } else {
        env.get_string(&common_symbols).ok().map(String::from)
    };
    let nk = qingjian_mobile::parse_symbol_list(
        nk_str.as_deref(),
        qingjian_mobile::MAX_NINE_KEY_PUNCT_ITEMS,
    );
    let common = qingjian_mobile::parse_symbol_list(
        common_str.as_deref(),
        qingjian_mobile::MAX_COMMON_SYMBOL_ITEMS,
    );
    let _ = with_handle(handle, |h| {
        h.keyboard
            .set_symbol_prefs(nk, common, pin_common_symbols == JNI_TRUE);
    });
}

/// 符号自定义页的缺省内容、快捷添加候选与上限（JSON）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_symbolPresetsJson<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
) -> jni::sys::jstring {
    env.new_string(qingjian_mobile::symbol_presets_json())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// 同步功能面板「键盘设置」就地开关状态（震动 / 气泡 / 全面屏适配 / 保留中文）。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetQuickToggles<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    haptic: jboolean,
    key_popup: jboolean,
    fullscreen_adapt: jboolean,
    keep_chinese: jboolean,
) {
    let _ = with_handle(handle, |h| {
        let game_keyboard = h.keyboard.quick_toggles().game_keyboard;
        h.keyboard.set_quick_toggles(QuickToggles {
            haptic: haptic == JNI_TRUE,
            key_popup: key_popup == JNI_TRUE,
            fullscreen_adapt: fullscreen_adapt == JNI_TRUE,
            keep_chinese: keep_chinese == JNI_TRUE,
            game_keyboard,
        });
    });
}

/// 设置当前应用的游戏键盘功能面板入口状态（`< 0` 隐藏，`0` 关闭，`> 0` 开启）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetGameKeyboard<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    state: jint,
) {
    let next = if state < 0 { None } else { Some(state != 0) };
    let _ = with_handle(handle, |h| {
        h.keyboard.set_game_keyboard(next);
    });
}

/// 同步「长按空格说话」开关。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetVoiceHoldSpace<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        let mut cfg = h.keyboard.gesture_config();
        cfg.voice_hold_space = enabled == JNI_TRUE;
        h.keyboard.set_gesture_config(cfg);
    });
}

/// 同步输入框上下文（直通 / 网址半角标点 / 隐私不学习 / 数字框自动切数字页）。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetInputContext<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    direct_input: jboolean,
    plain_punctuation: jboolean,
    private_input: jboolean,
    numbers: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_input_context(
            direct_input == JNI_TRUE,
            plain_punctuation == JNI_TRUE,
            private_input == JNI_TRUE,
            numbers == JNI_TRUE,
        );
    });
}

/// 同步输入框选区态（控制编辑板复制/剪切高亮或置灰），返回是否需要重绘。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetHasSelection<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    has_selection: jboolean,
) -> jboolean {
    let changed = with_handle(handle, |h| {
        h.keyboard.set_has_selection(has_selection == JNI_TRUE)
    })
    .unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}

/// 通知工具栏中间区是否由系统自动填充 / 验证码胶囊占据，返回是否有变化。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetToolsReplaced<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    replaced: jboolean,
) -> jboolean {
    let changed = with_handle(handle, |h| {
        h.keyboard.set_tools_replaced(replaced == JNI_TRUE)
    })
    .unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}

/// 当前是否处于可展示系统自动填充 / 验证码胶囊的空闲工具栏态。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileAcceptsInlineSuggestions<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let accepts = with_handle(handle, |h| h.keyboard.accepts_inline_suggestions()).unwrap_or(false);
    if accepts { JNI_TRUE } else { JNI_FALSE }
}

/// 设置候选字号与键面字号缩放比例。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetTextScales<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    text_scale: jfloat,
    key_text_scale: jfloat,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_text_scales(text_scale, key_text_scale);
    });
}

/// 设置剪贴板保留上限条数。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetClipboardLimit<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    limit: jint,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_clipboard_limit(limit.max(1) as usize);
    });
}

/// 开关剪贴板代码语法高亮。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetCodeHighlight<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_code_highlight(enabled == JNI_TRUE);
    });
}

/// 常用语「输入码」直通英文全键盘临时覆盖。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetCodeInputMode<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_code_input_mode(enabled == JNI_TRUE);
    });
}

/// 同步系统通讯录 JSON 到全自绘键盘会话；返回收进来的名字数，无效返回 -1。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetContacts<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    contacts_json: JString<'local>,
    details: jboolean,
) -> jint {
    let Ok(json) = env.get_string(&contacts_json).map(String::from) else {
        return -1;
    };
    with_handle(handle, |h| {
        h.keyboard
            .set_contacts_json_with_details(&json, details == JNI_TRUE)
    })
    .unwrap_or(-1)
}
