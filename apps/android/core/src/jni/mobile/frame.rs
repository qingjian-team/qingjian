//! 出帧：渲染进 Bitmap 或 HardwareBuffer，长按气泡与无障碍节点导出。

use ::jni::JNIEnv;
use ::jni::objects::{JIntArray, JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jlong, jstring};

use crate::jni::mobile::bitmap;

use super::with_handle;

/// 渲染当前帧并把脏矩形经 `AndroidBitmap_lockPixels` 零拷贝直写进 `bitmap`。
///
/// 有脏区且写入成功时把 `[x, y, width, height]` 填入 `out_dirty` 并返回 `true`，无变化返回 `false`。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileRenderToBitmap<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    bitmap: JObject<'local>,
    out_dirty: JIntArray<'local>,
) -> jboolean {
    let rendered = with_handle(handle, |h| {
        let dirty = h
            .keyboard
            .render()
            .map_err(|err| format!("keyboard render failed: {err}"))?;
        if dirty.is_empty() {
            return Ok(None);
        }
        let copied = bitmap::blit_dirty_to_bitmap(&env, &bitmap, &h.keyboard, dirty)?;
        Ok::<Option<bamboo_slip::DirtyRect>, String>(copied.then_some(dirty))
    });
    match rendered {
        Some(Ok(Some(dirty))) => {
            if !out_dirty.is_null() {
                let rect = [
                    dirty.x as jint,
                    dirty.y as jint,
                    dirty.width as jint,
                    dirty.height as jint,
                ];
                let _ = env.set_int_array_region(&out_dirty, 0, &rect);
            }
            JNI_TRUE
        }
        Some(Ok(None)) => JNI_FALSE,
        Some(Err(error)) => {
            tracing::error!(%error, "mobile keyboard render or bitmap blit failed");
            JNI_FALSE
        }
        None => JNI_FALSE,
    }
}

/// 渲染当前帧并把脏区（合并双缓冲另一槽位滞后脏区 `extra_*`）经 `AHardwareBuffer_lock` 零拷贝直写进共享显存。
///
/// 返回值：`1` = 已渲染并写入，`0` = 无变化，`-1` = 硬件缓冲写入失败（宿主应立即降级到软件 `Bitmap`）。
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileRenderToHardwareBuffer<
    'local,
>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    hardware_buffer: JObject<'local>,
    extra_x: jint,
    extra_y: jint,
    extra_w: jint,
    extra_h: jint,
    out_dirty: JIntArray<'local>,
) -> jint {
    let extra = if extra_w > 0 && extra_h > 0 {
        bamboo_slip::DirtyRect {
            x: extra_x.max(0) as u32,
            y: extra_y.max(0) as u32,
            width: extra_w as u32,
            height: extra_h as u32,
        }
    } else {
        bamboo_slip::DirtyRect::empty()
    };
    let rendered = with_handle(handle, |h| {
        let dirty = h
            .keyboard
            .render()
            .map_err(|err| format!("keyboard render failed: {err}"))?;
        if dirty.is_empty() {
            return Ok(None);
        }
        let (w, h_px) = h.keyboard.size();
        let blit_dirty = dirty.union(extra).clip_to(w, h_px);
        let copied = match bitmap::blit_dirty_to_hardware_buffer(
            &env,
            &hardware_buffer,
            &h.keyboard,
            blit_dirty,
        ) {
            Ok(copied) => copied,
            Err(err) => {
                // 降级到软件 Bitmap 时强制下一帧全量重绘，避免返回空脏区
                h.keyboard.on_memory_warning();
                return Err(err);
            }
        };
        Ok::<Option<bamboo_slip::DirtyRect>, String>(copied.then_some(dirty))
    });
    match rendered {
        Some(Ok(Some(dirty))) => {
            if !out_dirty.is_null() {
                let rect = [
                    dirty.x as jint,
                    dirty.y as jint,
                    dirty.width as jint,
                    dirty.height as jint,
                ];
                let _ = env.set_int_array_region(&out_dirty, 0, &rect);
            }
            1
        }
        Some(Ok(None)) => 0,
        Some(Err(error)) => {
            tracing::error!(%error, "mobile keyboard render or HardwareBuffer write failed");
            -1
        }
        None => -1,
    }
}

/// 启用或关闭 Android 原生越顶长按选择气泡（开启后允许气泡向上越出键盘画布顶边，画布内不再重复绘制）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetNativeChoicePopup<
    'local,
>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    enabled: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_native_choice_popup(enabled == JNI_TRUE);
    });
}

/// 读取当前长按选择气泡的几何与高亮状态 JSON；无活动气泡时返回 null。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileChoicePopupJson<'local>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jstring {
    let Some(Some(json)) = with_handle(handle, |h| h.keyboard.choice_popup_json()) else {
        return std::ptr::null_mut();
    };
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// 导出当前画面所有可交互区域的无障碍节点 JSON（供 TalkBack `ExploreByTouchHelper` 按需消费）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileAccessibilityNodes<
    'local,
>(
    env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jstring {
    let Some(json) = with_handle(handle, |h| h.keyboard.accessibility_nodes_json()) else {
        return std::ptr::null_mut();
    };
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}
