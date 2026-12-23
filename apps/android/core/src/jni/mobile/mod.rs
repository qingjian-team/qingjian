//! Android 全自绘移动端键盘的 JNI 出口（`qingjian-mobile` + `AndroidBitmap_lockPixels` 零拷贝直写）。
//!
//! 热路径（触摸、定时、脏矩形贴屏）全程零 JSON、零临时像素缓冲分配；每个出口均拦 panic。

mod bench;
mod bitmap;
mod cloud;
mod config;
mod delete;
mod frame;
mod input;
mod lifecycle;
mod overlays;
mod panel;
mod top_bar;
mod voice;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_TRUE, jboolean, jfloat, jint, jlong, jstring};
use bamboo_slip::TouchPhase;
use qingjian_mobile::KeyboardMode;

use crate::mobile_handle::MobileHandle;

/// 运行 M2 实机基准测试（真实词库 + `AndroidBitmap_lockPixels` 零拷贝脏矩形贴屏），返回指标汇总文本。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileBench<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    data_dir: JString<'local>,
    user_dir: JString<'local>,
    width_pt: jfloat,
    height_pt: jfloat,
    scale: jfloat,
    dark: jboolean,
    bitmap: JObject<'local>,
) -> jstring {
    super::logging::init(None);
    let (Ok(data_dir), Ok(user_dir)) = (
        env.get_string(&data_dir).map(String::from),
        env.get_string(&user_dir).map(String::from),
    ) else {
        return std::ptr::null_mut();
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        bench::run_bench(
            &env,
            Path::new(&data_dir),
            Path::new(&user_dir),
            width_pt,
            height_pt,
            scale,
            dark == JNI_TRUE,
            &bitmap,
        )
    }));
    let text = match result {
        Ok(Ok(report)) => report,
        Ok(Err(error)) => {
            tracing::error!(%error, "mobile keyboard benchmark failed");
            format!("ERROR: {error}")
        }
        Err(_) => {
            tracing::error!("mobile keyboard benchmark panicked");
            "ERROR: panic".to_owned()
        }
    };
    env.new_string(text)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

fn with_handle<T>(handle: jlong, operate: impl FnOnce(&mut MobileHandle) -> T) -> Option<T> {
    if handle == 0 {
        return None;
    }
    // SAFETY: 句柄来自 `mobileCreate`，Kotlin 侧只在主线程访问，销毁后置 0。
    let handle = unsafe { &mut *(handle as *mut MobileHandle) };
    catch_unwind(AssertUnwindSafe(|| operate(handle))).ok()
}

fn mode_from_raw(raw: jint) -> KeyboardMode {
    KeyboardMode::from_raw(raw.clamp(0, 255) as u8)
}

fn touch_phase_from_raw(raw: jint) -> Option<TouchPhase> {
    match raw {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Move),
        2 => Some(TouchPhase::Up),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}
