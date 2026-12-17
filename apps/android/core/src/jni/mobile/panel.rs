//! 覆盖面板的开关，剪贴板与常用语。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jlong, jstring};

use super::with_handle;

/// 当前是否有覆盖面板处于打开状态。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileHasOpenPanel<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let open = with_handle(handle, |h| h.keyboard.has_open_panel()).unwrap_or(false);
    if open { JNI_TRUE } else { JNI_FALSE }
}

/// 关闭当前覆盖面板回到键盘；若确实关掉了面板返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileClosePanel<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let closed = with_handle(handle, |h| h.keyboard.close_panel()).unwrap_or(false);
    if closed { JNI_TRUE } else { JNI_FALSE }
}

/// 打开剪贴板或常用语面板。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOpenClipboardPanel<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    phrases_first: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.open_clipboard_panel(phrases_first == JNI_TRUE);
    });
}

/// 打开功能面板；`tab < 0` 恢复上次记忆页签，`0` 为常用功能、`1` 为键盘设置。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOpenFunctionsPanel<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    tab: jint,
) {
    let _ = with_handle(handle, |h| {
        let explicit = (tab >= 0).then_some(tab as usize);
        h.keyboard.open_functions_panel(explicit);
    });
}

/// 通知剪贴板历史已更新，若剪贴板面板正开着则刷新数据并返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileRefreshClipboard<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let refreshed = with_handle(handle, |h| h.keyboard.refresh_clipboard()).unwrap_or(false);
    if refreshed { JNI_TRUE } else { JNI_FALSE }
}

/// 重新加载用户常用语输入码表，若常用语面板正开着则刷新数据并返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileReloadPhrases<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let refreshed = with_handle(handle, |h| h.keyboard.reload_phrases()).unwrap_or(false);
    if refreshed { JNI_TRUE } else { JNI_FALSE }
}

/// 导出剪贴板页签当前可见图片缩略图槽位 JSON（无图片或不在剪贴板页签返回 null）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileClipboardImagesJson<
    'local,
>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jstring {
    let Some(json) = with_handle(handle, |h| h.keyboard.visible_clipboard_images_json()) else {
        return std::ptr::null_mut();
    };
    if json.is_empty() {
        return std::ptr::null_mut();
    }
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}
