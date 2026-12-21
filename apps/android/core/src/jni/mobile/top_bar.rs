//! 顶部自绘浮条（常用语 / 剪贴板编辑条、快捷翻译条）的 Android JNI 出口。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jlong};

use super::with_handle;

/// 键盘顶上是否开着常用语编辑条或快捷翻译条。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileHasTopBar<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let open = with_handle(handle, |h| h.keyboard.has_top_bar()).unwrap_or(false);
    if open { JNI_TRUE } else { JNI_FALSE }
}

/// 打开快捷翻译条；`source` / `target` 为语种代码，取不到时按中译英。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOpenTranslateBar<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    source: JString<'local>,
    target: JString<'local>,
) -> jboolean {
    let source = if source.is_null() {
        "zh".to_owned()
    } else {
        env.get_string(&source)
            .map(String::from)
            .unwrap_or_else(|_| "zh".to_owned())
    };
    let target = if target.is_null() {
        "en".to_owned()
    } else {
        env.get_string(&target)
            .map(String::from)
            .unwrap_or_else(|_| "en".to_owned())
    };
    let has_cmds = with_handle(handle, |h| {
        let cmds = h.keyboard.open_translate_bar(&source, &target);
        h.push_commands(cmds)
    })
    .unwrap_or(false);
    if has_cmds { JNI_TRUE } else { JNI_FALSE }
}

/// 收起顶部浮条；`confirm_translate` 为真时把翻译条已有的译文上屏。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCloseTopBar<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    confirm_translate: jboolean,
) -> jboolean {
    let has_cmds = with_handle(handle, |h| {
        let cmds = h.keyboard.close_top_bar(confirm_translate == JNI_TRUE);
        h.push_commands(cmds)
    })
    .unwrap_or(false);
    if has_cmds { JNI_TRUE } else { JNI_FALSE }
}

/// 回传第 `seq` 次翻译的译文；过期序号不改状态，返回是否要重画。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetTranslateResult<
    'local,
>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    seq: jlong,
    translated: JString<'local>,
) -> jboolean {
    let translated = if translated.is_null() {
        String::new()
    } else {
        env.get_string(&translated)
            .map(String::from)
            .unwrap_or_default()
    };
    let changed = with_handle(handle, |h| {
        h.keyboard
            .set_translate_result(seq.max(0) as u64, &translated)
    })
    .unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}

/// 回传第 `seq` 次翻译失败的提示；过期序号不改状态，返回是否要重画。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetTranslateError<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    seq: jlong,
    message: JString<'local>,
) -> jboolean {
    let message = if message.is_null() {
        "翻译失败".to_owned()
    } else {
        env.get_string(&message)
            .map(String::from)
            .unwrap_or_else(|_| "翻译失败".to_owned())
    };
    let changed = with_handle(handle, |h| {
        h.keyboard.set_translate_error(seq.max(0) as u64, &message)
    })
    .unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}
