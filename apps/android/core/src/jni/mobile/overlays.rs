//! 共享自绘浮层（顶部提示条、验证码胶囊、同步霓虹灯、全屏图片预览）的 JNI 出口。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jlong};

use super::with_handle;

/// 在候选条区域展示一条顶部轻提示，返回需要预约的下次 tick 延迟（毫秒，0 表示无需预约）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileShowNotice<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    message: JString<'local>,
    action_id: JString<'local>,
    duration_ms: jlong,
    now_ms: jlong,
) -> jlong {
    let message = env
        .get_string(&message)
        .map(String::from)
        .unwrap_or_default();
    let action_id = if action_id.is_null() {
        String::new()
    } else {
        env.get_string(&action_id)
            .map(String::from)
            .unwrap_or_default()
    };
    with_handle(handle, |h| {
        h.keyboard
            .show_notice(
                &message,
                &action_id,
                duration_ms.max(0) as u64,
                now_ms.max(0) as u64,
            )
            .unwrap_or(0) as jlong
    })
    .unwrap_or(0)
}

/// 隐藏顶部轻提示条；若此前正展示返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileHideNotice<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let hidden = with_handle(handle, |h| h.keyboard.hide_notice()).unwrap_or(false);
    if hidden { JNI_TRUE } else { JNI_FALSE }
}

/// 查询当前是否正展示顶部轻提示条。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileHasNotice<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let shown = with_handle(handle, |h| h.keyboard.has_notice()).unwrap_or(false);
    if shown { JNI_TRUE } else { JNI_FALSE }
}

/// 触发同步边缘霓虹灯；返回下次动画 tick 延迟（毫秒，0 表示已结束）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileTriggerSyncNeon<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    phase: JString<'local>,
    speed_bytes_per_sec: jlong,
    animated: jboolean,
    now_ms: jlong,
) -> jlong {
    let phase = env.get_string(&phase).map(String::from).unwrap_or_default();
    with_handle(handle, |h| {
        let (_, next) = h.keyboard.trigger_sync_neon(
            &phase,
            speed_bytes_per_sec.max(0) as u64,
            animated == JNI_TRUE,
            now_ms.max(0) as u64,
        );
        next.unwrap_or(0) as jlong
    })
    .unwrap_or(0)
}

/// 关闭全屏剪贴板图片预览浮层并释放位图缓存。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCloseImagePreview<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let closed = with_handle(handle, |h| h.keyboard.close_image_preview()).unwrap_or(false);
    if closed { JNI_TRUE } else { JNI_FALSE }
}

/// 查询当前是否正展示全屏剪贴板图片预览浮层。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileHasImagePreview<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let shown = with_handle(handle, |h| h.keyboard.has_image_preview()).unwrap_or(false);
    if shown { JNI_TRUE } else { JNI_FALSE }
}
