//! 删除键的划键与拖删。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jlong, jstring};

use super::with_handle;

/// 宿主在 `PrepareBackspace` 时回传删除键按下前的光标前正文快照（null 表示清空）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetBeforeBackspace<
    'local,
>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    text: JString<'local>,
) {
    if text.is_null() {
        let _ = with_handle(handle, |h| h.keyboard.clear_before_backspace());
        return;
    }
    let Ok(text) = env.get_string(&text).map(String::from) else {
        return;
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.set_before_backspace(&text);
    });
}

/// 删除键下滑删整行：传入当前光标前正文，返回还需删除的后缀并在内部挂好「撤销」。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileApplyDeleteLine<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    remaining: JString<'local>,
) -> jstring {
    let remaining = if remaining.is_null() {
        String::new()
    } else {
        env.get_string(&remaining)
            .map(String::from)
            .unwrap_or_default()
    };
    let to_delete =
        with_handle(handle, |h| h.keyboard.apply_delete_line(&remaining)).unwrap_or_default();
    env.new_string(to_delete)
        .map(JString::into_raw)
        .unwrap_or_else(|_| std::ptr::null_mut())
}

/// 删除键快速左划删一词：传入当前光标前正文，返回还需删除的后缀并在内部挂好「撤销」。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileApplyDeleteWord<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    remaining: JString<'local>,
) -> jstring {
    let remaining = if remaining.is_null() {
        String::new()
    } else {
        env.get_string(&remaining)
            .map(String::from)
            .unwrap_or_default()
    };
    let to_delete =
        with_handle(handle, |h| h.keyboard.apply_delete_word(&remaining)).unwrap_or_default();
    env.new_string(to_delete)
        .map(JString::into_raw)
        .unwrap_or_else(|_| std::ptr::null_mut())
}

/// 删除键左拖在非组句态删一格：返回 null 表示删不动停循环，否则返回需删除的后缀（可能为空串代表首删已吞）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileApplyDeleteDragStep<
    'local,
>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    remaining: JString<'local>,
) -> jstring {
    let remaining = if remaining.is_null() {
        String::new()
    } else {
        env.get_string(&remaining)
            .map(String::from)
            .unwrap_or_default()
    };
    let Some(to_delete) =
        with_handle(handle, |h| h.keyboard.apply_delete_drag_step(&remaining)).flatten()
    else {
        return std::ptr::null_mut();
    };
    env.new_string(to_delete)
        .map(JString::into_raw)
        .unwrap_or_else(|_| std::ptr::null_mut())
}

/// 删除键左拖在非组句态松手结算：净删除非空时挂「撤销」并返回 true 表示候选条需重绘。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileFinishDeleteDrag<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    now_before_cursor: JString<'local>,
) -> jboolean {
    let now = if now_before_cursor.is_null() {
        String::new()
    } else {
        env.get_string(&now_before_cursor)
            .map(String::from)
            .unwrap_or_default()
    };
    let changed = with_handle(handle, |h| h.keyboard.finish_delete_drag(&now)).unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}
