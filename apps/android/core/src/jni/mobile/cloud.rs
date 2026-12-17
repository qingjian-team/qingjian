//! 云联想、云释义兜底与按流量计费的网络状态。

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jlong};
use qingjian_core::{NoGlossFiller, NoPredictor};
use qingjian_predict::{CloudGlossFiller, CloudPredictor};

use crate::CloudSettings;

use super::with_handle;

/// 接入或断开全自绘键盘的云联想（`settings_json` 为 null 时断开）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetCloud<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    settings_json: JString<'local>,
) -> jboolean {
    let settings: Option<CloudSettings> = if settings_json.is_null() {
        None
    } else {
        env.get_string(&settings_json)
            .ok()
            .and_then(|s| serde_json::from_str(&String::from(s)).ok())
    };
    let connected = with_handle(handle, |h| match settings.as_ref() {
        Some(cfg) => match CloudPredictor::new(&cfg.predict_config()) {
            Ok(predictor) => {
                h.keyboard.set_predictor(Box::new(predictor));
                true
            }
            Err(error) => {
                tracing::warn!(%error, "mobile cloud prediction config failed to load");
                h.keyboard.set_predictor(Box::new(NoPredictor));
                false
            }
        },
        None => {
            h.keyboard.set_predictor(Box::new(NoPredictor));
            false
        }
    })
    .unwrap_or(false);
    if connected { JNI_TRUE } else { JNI_FALSE }
}

/// 接入或断开全自绘键盘的云端释义兜底（`settings_json` 为 null 时关闭）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetGlossFill<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    settings_json: JString<'local>,
) -> jboolean {
    let settings: Option<CloudSettings> = if settings_json.is_null() {
        None
    } else {
        env.get_string(&settings_json)
            .ok()
            .and_then(|s| serde_json::from_str(&String::from(s)).ok())
    };
    let enabled = with_handle(handle, |h| match settings.as_ref() {
        Some(cfg) => match CloudGlossFiller::new(&cfg.predict_config()) {
            Ok(filler) => {
                h.keyboard.set_gloss_filler(Box::new(filler));
                true
            }
            Err(error) => {
                tracing::warn!(%error, "mobile cloud gloss config failed to load");
                h.keyboard.set_gloss_filler(Box::new(NoGlossFiller));
                false
            }
        },
        None => {
            h.keyboard.set_gloss_filler(Box::new(NoGlossFiller));
            false
        }
    })
    .unwrap_or(false);
    if enabled { JNI_TRUE } else { JNI_FALSE }
}

/// 开关输入统计与云联想（工具框打开时关，关闭时恢复）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetMetered<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    metered: jboolean,
) {
    let _ = with_handle(handle, |h| {
        h.keyboard.set_metered(metered == JNI_TRUE);
    });
}

/// 更新云联想光标前后文。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobileSetSurrounding<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
    before: JString<'local>,
    after: JString<'local>,
) {
    let before = if before.is_null() {
        String::new()
    } else {
        env.get_string(&before)
            .map(String::from)
            .unwrap_or_default()
    };
    let after = if after.is_null() {
        String::new()
    } else {
        env.get_string(&after).map(String::from).unwrap_or_default()
    };
    let _ = with_handle(handle, |h| {
        h.keyboard.set_surrounding(before, after);
    });
}

/// 当前是否处于云联想活跃态（供宿主按需轮询）。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobilePredictionActive<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let active = with_handle(handle, |h| h.keyboard.prediction_active()).unwrap_or(false);
    if active { JNI_TRUE } else { JNI_FALSE }
}

/// 轮询云联想结果并插入候选条，有新候选返回 true。
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_mobilePollPrediction<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    let changed = with_handle(handle, |h| h.keyboard.poll_prediction()).unwrap_or(false);
    if changed { JNI_TRUE } else { JNI_FALSE }
}
