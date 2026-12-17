//! 句柄的创建、销毁、尺寸、外观、重置与内存警告。

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jfloat, jint, jlong};
use qingjian_mobile::{MobileKeyboard, SurfaceMetrics};

use crate::mobile_handle::MobileHandle;

use super::{mode_from_raw, with_handle};

/// 创建全自绘移动端键盘句柄；失败返回 0。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileCreate<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    data_dir: JString<'local>,
    user_dir: JString<'local>,
    width_pt: jfloat,
    height_pt: jfloat,
    scale: jfloat,
    full_width_punct: jboolean,
    height_percent: jint,
    dark: jboolean,
    mode: jint,
) -> jlong {
    crate::jni::logging::init(None);
    let (Ok(data_dir), Ok(user_dir)) = (
        env.get_string(&data_dir).map(String::from),
        env.get_string(&user_dir).map(String::from),
    ) else {
        return 0;
    };
    let metrics = SurfaceMetrics {
        width_pt,
        height_pt,
        scale,
        safe_bottom_pt: 0.0,
        needs_globe_key: false,
        chinese_mode: true,
        full_width_punct: full_width_punct == JNI_TRUE,
        height_percent: height_percent.clamp(60, 150) as u16,
    };
    let created = catch_unwind(|| {
        let mut keyboard = MobileKeyboard::open(
            Path::new(&data_dir),
            Some(Path::new(&user_dir)),
            metrics,
            dark == JNI_TRUE,
        )?;
        let initial_mode = mode_from_raw(mode);
        let _ = keyboard.set_mode(initial_mode);
        Ok::<MobileHandle, qingjian_mobile::MobileError>(MobileHandle::new(keyboard))
    });
    match created {
        Ok(Ok(handle)) => Box::into_raw(Box::new(handle)) as jlong,
        Ok(Err(error)) => {
            tracing::error!(%error, "mobile keyboard failed to initialize");
            0
        }
        Err(_) => {
            tracing::error!("mobile keyboard panicked while initializing");
            0
        }
    }
}

/// 销毁全自绘键盘句柄并落盘学习数据。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileDestroy<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) {
    if handle == 0 {
        return;
    }
    // SAFETY: 句柄来自 `mobileCreate` 的 `Box::into_raw`，Kotlin 侧销毁后不再使用。
    let mut handle = unsafe { Box::from_raw(handle as *mut MobileHandle) };
    let _ = catch_unwind(AssertUnwindSafe(|| handle.reset()));
}

/// 返回当前画布像素尺寸，打包为 `(width_px << 32) | height_px`。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSize<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jlong {
    with_handle(handle, |h| {
        let (w, h) = h.keyboard.size();
        (((w as u64) << 32) | (h as u64)) as jlong
    })
    .unwrap_or(0)
}

/// 更新容器尺寸、缩放与高度百分比。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileResize<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    width_pt: jfloat,
    height_pt: jfloat,
    scale: jfloat,
    full_width_punct: jboolean,
    height_percent: jint,
) {
    let _ = with_handle(handle, |h| {
        let metrics = SurfaceMetrics {
            width_pt,
            height_pt,
            scale,
            safe_bottom_pt: 0.0,
            needs_globe_key: false,
            chinese_mode: h.keyboard.session().chinese_mode(),
            full_width_punct: full_width_punct == JNI_TRUE,
            height_percent: height_percent.clamp(60, 150) as u16,
        };
        h.keyboard.resize(metrics);
    });
}

/// 切换主题与深浅模式。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetAppearance<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    theme_id: JString<'local>,
    dark: jboolean,
) {
    let Ok(theme_id) = env.get_string(&theme_id).map(String::from) else {
        return;
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.set_appearance(&theme_id, dark == JNI_TRUE);
    });
}

/// 更新回车键文案（如「换行」「发送」「搜索」）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetReturnLabel<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    label: JString<'local>,
) {
    let Ok(label) = env.get_string(&label).map(String::from) else {
        return;
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.set_return_label(&label);
    });
}

/// 收尾当前组句（上屏拼音原始串 / 日语平假名 / 注音首候选），返回是否产生了待执行宿主命令。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSettle<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let has_commands = with_handle(handle, |h| {
        let commands = h.keyboard.settle_session();
        h.push_commands(commands)
    })
    .unwrap_or(false);
    if has_commands { JNI_TRUE } else { JNI_FALSE }
}

/// 焦点切换或键盘收起：重置组句状态并落盘学习数据。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileReset<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) {
    let _ = with_handle(handle, MobileHandle::reset);
}

/// 响应系统 `onTrimMemory`：释放底图与文字缓存并落盘学习数据。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileMemoryWarning<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) {
    let _ = with_handle(handle, |h| h.keyboard.on_memory_warning());
}
