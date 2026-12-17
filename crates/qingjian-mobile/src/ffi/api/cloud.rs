//! 云联想与云释义的桥接：取请求、交回结果。

use std::ffi::c_char;

use std::sync::Arc;

use qingjian_core::{NoGlossFiller, NoPredictor};
use qingjian_predict::PredictConfig;

use crate::cloud::SLOTS;
use crate::ffi::c_str_opt;
use crate::ffi::cloud_bridge::{BridgeGlossFiller, BridgePredictor, shared_policy};
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;

/// 接入或断开云联想与云释义兜底桥接（宿主用系统 `URLSession` 收发，Rust 不联网）。
/// `base_url` 是接口地址，`model` 写进请求体；云端词个数、整句补全与节奏用手机共用的那一档（[`crate::cloud`]）。
///
/// # Safety
/// `handle` 必须有效；`base_url`、`model` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_set_cloud_bridge(
    handle: *mut QjMobileHandle,
    base_url: *const c_char,
    model: *const c_char,
    predict_enabled: u8,
    gloss_enabled: u8,
) {
    ffi_guard("qj_mobile_set_cloud_bridge", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let base_url = unsafe { c_str_opt(base_url) }.unwrap_or_default().trim();
        let model = unsafe { c_str_opt(model) }.unwrap_or_default();
        let chat = shared_policy(base_url, model);
        if predict_enabled != 0 {
            let policy = PredictConfig {
                automatic: true,
                slots: SLOTS,
                sentence: true,
                ..PredictConfig::default()
            }
            .policy();
            let (predictor, state) = BridgePredictor::new(policy, base_url, Arc::clone(&chat));
            handle.cloud_predictor = Some(state);
            handle.keyboard.set_predictor(Box::new(predictor));
        } else {
            handle.cloud_predictor = None;
            handle.keyboard.set_predictor(Box::new(NoPredictor));
        }

        if gloss_enabled != 0 {
            let (filler, state) = BridgeGlossFiller::new(base_url, chat);
            handle.cloud_gloss = Some(state);
            handle.keyboard.set_gloss_filler(Box::new(filler));
        } else {
            handle.cloud_gloss = None;
            handle.keyboard.set_gloss_filler(Box::new(NoGlossFiller));
        }
    })
}

/// 当前是否处于自动云联想活跃态（正在组句且已开启云联想）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_prediction_active(handle: *const QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_prediction_active", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        u8::from(handle.keyboard.prediction_active())
    })
}

/// 取出待发的云联想请求 `{"seq":…,"delay_ms":…,"timeout_ms":…,"headers":{…},"body":"<HTTP 请求体>"}`
/// （或 `{"cancelled":true}`）：等 `delay_ms` 再发，期间取到更新的请求就作废这条。无待发请求返回 null。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_take_prediction_request_json(
    handle: *mut QjMobileHandle,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_take_prediction_request_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let Some(state) = &handle.cloud_predictor else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let outbound = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take_outbound_json();
        let Some(json) = outbound else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text = json;
        if !out_len.is_null() {
            unsafe { *out_len = handle.last_query_text.len() };
        }
        handle.last_query_text.as_ptr()
    })
}

/// 交回 `seq` 那条云联想请求的响应：`status` 是 HTTP 状态码，没收到响应（超时、断网）时传 0。
/// 收下结果就立刻合入候选条，候选条有变化返回非 0。接口拒了能改写的地方时排好重发，
/// 宿主之后照常取请求就会拿到；序号已被更新的请求顶掉时什么都不做。
///
/// # Safety
/// `handle` 必须有效；`response` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_push_prediction_response(
    handle: *mut QjMobileHandle,
    seq: u64,
    status: u16,
    response: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_push_prediction_response", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let Some(response) = (unsafe { c_str_opt(response) }) else {
            return 0;
        };
        let Some(state) = &handle.cloud_predictor else {
            return 0;
        };
        let accepted = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_response(seq, status, response);
        u8::from(accepted && handle.keyboard.poll_prediction())
    })
}

/// 取出一批待问云端的释义兜底请求 `{"id":…,"timeout_ms":…,"headers":{…},"body":"<HTTP 请求体>"}`
/// （同一学习语言，最多 `max_batch` 个词，或上一批被拒后改写好的重发）；没有返回 null。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_take_gloss_request_json(
    handle: *mut QjMobileHandle,
    max_batch: u32,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_take_gloss_request_json", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let Some(state) = &handle.cloud_gloss else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        let batch = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take_request_json(max_batch.clamp(1, 32) as usize);
        let Some(json) = batch else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text = json;
        if !out_len.is_null() {
            unsafe { *out_len = handle.last_query_text.len() };
        }
        handle.last_query_text.as_ptr()
    })
}

/// 交回 `id` 那批释义兜底请求的响应（`status` 同 [`qj_mobile_push_prediction_response`]），
/// 收下的释义立刻写入个人释义表，返回写入条数。被拒后的重发同样排进下一次取请求。
///
/// # Safety
/// `handle` 必须有效；`response` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_push_gloss_response(
    handle: *mut QjMobileHandle,
    id: u64,
    status: u16,
    response: *const c_char,
) -> u32 {
    ffi_guard("qj_mobile_push_gloss_response", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let Some(response) = (unsafe { c_str_opt(response) }) else {
            return 0;
        };
        let Some(state) = &handle.cloud_gloss else {
            return 0;
        };
        let count = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_response(id, status, response);
        if count > 0 {
            let _ = handle.keyboard.poll_prediction();
        }
        u32::try_from(count).unwrap_or(u32::MAX)
    })
}
