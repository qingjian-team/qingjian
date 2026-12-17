//! 触摸与定时、取命令、拼音行、补全、撤销条与高度调节。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jfloat, jint, jlong, jstring};
use bamboo_slip::TouchEvent;

use crate::mobile_handle::{MobileHandle, encode_command};

use super::{touch_phase_from_raw, with_handle};

/// 投递触摸事件，返回打包后的 64 位结果（见 [`crate::mobile_handle::MobileHandle::pack_outcome`]）。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOnTouch<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    pointer_id: jint,
    phase: jint,
    x: jfloat,
    y: jfloat,
    time_ms: jlong,
) -> jlong {
    let Some(phase) = touch_phase_from_raw(phase) else {
        return 0;
    };
    with_handle(handle, |h| {
        let outcome = h.keyboard.on_touch(TouchEvent {
            id: pointer_id as u64,
            phase,
            x,
            y,
            time_ms: time_ms.max(0) as u64,
        });
        h.pack_outcome(outcome)
    })
    .unwrap_or(0)
}

/// 驱动长按退格连删等定时器回调，返回打包后的 64 位结果。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOnTick<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    now_ms: jlong,
) -> jlong {
    with_handle(handle, |h| {
        let outcome = h.keyboard.on_tick(now_ms.max(0) as u64);
        h.pack_outcome(outcome)
    })
    .unwrap_or(0)
}

/// 取出下一条待执行宿主命令（`C:<text>` / `B` / `N` / `G`），队列空返回 null。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileNextCommand<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jstring {
    let Some(command) = with_handle(handle, MobileHandle::pop_command).flatten() else {
        return std::ptr::null_mut();
    };
    env.new_string(encode_command(command))
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// 读取当前组句的拼音/假名串（空串表示不在组句，供 Android 同步 `InputConnection.setComposingText`）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobilePreedit<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jstring {
    let Some(preedit) = with_handle(handle, |h| h.keyboard.preedit().to_owned()) else {
        return std::ptr::null_mut();
    };
    if preedit.is_empty() {
        return std::ptr::null_mut();
    }
    env.new_string(preedit)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// 非组句态按光标前文字刷新邮箱后缀或算式结果补全；候选有变化返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileComplete<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    before_cursor: JString<'local>,
) -> jboolean {
    let Ok(before) = env.get_string(&before_cursor).map(String::from) else {
        return JNI_FALSE;
    };
    let changed = with_handle(handle, |h| h.keyboard.complete(&before)).unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}

/// 删除键上滑清空光标前文字后，在候选条放一个「撤销」按钮。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOfferUndoClear<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    text: JString<'local>,
) {
    let Ok(text) = env.get_string(&text).map(String::from) else {
        return;
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.offer_undo_clear(&text);
    });
}

/// 当前是否处于键盘高度调节手柄模式。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileIsResizing<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let resizing = with_handle(handle, |h| h.keyboard.is_resizing()).unwrap_or(false);
    if resizing { JNI_TRUE } else { JNI_FALSE }
}

/// 投递高度手柄屏幕级上下拖动位移，返回是否产生了待执行命令（`R:<percent>:<commit>`）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileOnResizeDrag<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    delta_px: jfloat,
    done: jboolean,
) -> jboolean {
    let has_commands = with_handle(handle, |h| {
        let commands = h.keyboard.on_resize_drag(delta_px, done == JNI_TRUE);
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}
