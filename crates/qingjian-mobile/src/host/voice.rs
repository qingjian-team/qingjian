//! 宿主 App 火山引擎豆包流式语音识别 C FFI。

use std::ffi::c_char;
use std::sync::{Mutex, PoisonError};

use qingjian_core::{Transcriber, TranscriptEvent};
use qingjian_voice::{VolcengineConfig, VolcengineTranscriber};
use serde_json::json;

use super::into_c_string;
use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;

static ACTIVE: Mutex<Option<VolcengineTranscriber>> = Mutex::new(None);

fn build_config(api_key: &str, resource_id: &str) -> Option<VolcengineConfig> {
    let key = api_key.trim();
    if key.is_empty() {
        return None;
    }
    let resource = if resource_id.trim().is_empty() {
        VolcengineConfig::HOURLY
    } else {
        resource_id.trim()
    };
    Some(VolcengineConfig::new(key, resource))
}

/// 同步测试火山引擎语音识别连通性，返回 `{"ok":true,"message":"..."}`（应在后台线程调用）。
///
/// # Safety
/// `api_key` 与 `resource_id` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_voice_test(
    api_key: *const c_char,
    resource_id: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_voice_test", || {
        let api_key = unsafe { c_str_opt(api_key) }.unwrap_or("");
        let resource_id = unsafe { c_str_opt(resource_id) }.unwrap_or("");
        let Some(config) = build_config(api_key, resource_id) else {
            return into_c_string(
                json!({"ok": false, "message": "还没填语音识别 API Key"}).to_string(),
            );
        };
        let payload = match qingjian_voice::volcengine::test_connection(&config) {
            Ok(elapsed) => json!({
                "ok": true,
                "message": format!("连上了，用时 {} 毫秒", elapsed.as_millis())
            }),
            Err(message) => json!({
                "ok": false,
                "message": message
            }),
        };
        into_c_string(payload.to_string())
    })
}

/// 启动一段新的火山引擎流式语音识别（16kHz 单声道 PCM-16）；成功返回非 0。
///
/// # Safety
/// `api_key` 与 `resource_id` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_voice_start(
    api_key: *const c_char,
    resource_id: *const c_char,
    sample_rate: u32,
) -> u8 {
    ffi_guard("qj_host_voice_start", || {
        let api_key = unsafe { c_str_opt(api_key) }.unwrap_or("");
        let resource_id = unsafe { c_str_opt(resource_id) }.unwrap_or("");
        let Some(config) = build_config(api_key, resource_id) else {
            return 0;
        };
        let mut transcriber = VolcengineTranscriber::new(config);
        if !transcriber.available() {
            return 0;
        }
        let rate = if sample_rate == 0 {
            16_000
        } else {
            sample_rate
        };
        transcriber.start(rate);
        let mut slot = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut previous) = slot.take() {
            previous.cancel();
        }
        *slot = Some(transcriber);
        1
    })
}

/// 喂入单声道 16-bit PCM 音频块。
///
/// # Safety
/// `pcm` 非空时必须指向至少 `len` 个 `i16` 可读样本。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_voice_feed(pcm: *const i16, len: usize) {
    ffi_guard("qj_host_voice_feed", || {
        if pcm.is_null() || len == 0 {
            return;
        }
        // SAFETY: 上面已排除空指针与 0 长度；调用方保证 `pcm` 指向至少 `len` 个可读样本。
        let samples = unsafe { std::slice::from_raw_parts(pcm, len) };
        let mut slot = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(transcriber) = slot.as_mut() {
            transcriber.feed(samples);
        }
    })
}

/// 结束录音，等待最终识别事件。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_voice_finish() {
    ffi_guard("qj_host_voice_finish", || {
        let mut slot = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(transcriber) = slot.as_mut() {
            transcriber.finish();
        }
    })
}

/// 取消当前识别并清理会话。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_voice_cancel() {
    ffi_guard("qj_host_voice_cancel", || {
        let mut slot = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut transcriber) = slot.take() {
            transcriber.cancel();
        }
    })
}

/// 非阻塞轮询一条识别事件 JSON：`{"type":"partial"|"final"|"error","text":"..."}`；无事件返回 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_voice_poll() -> *mut c_char {
    ffi_guard("qj_host_voice_poll", || {
        let event = {
            let mut slot = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(transcriber) = slot.as_mut() else {
                return std::ptr::null_mut();
            };
            let ev = transcriber.poll();
            if matches!(
                ev,
                Some(TranscriptEvent::Final(_) | TranscriptEvent::Error(_))
            ) {
                *slot = None;
            }
            ev
        };
        let Some(event) = event else {
            return std::ptr::null_mut();
        };
        let payload = match event {
            TranscriptEvent::Partial(text) => json!({"type": "partial", "text": text}),
            TranscriptEvent::Final(text) => json!({"type": "final", "text": text}),
            TranscriptEvent::Error(message) => json!({"type": "error", "text": message}),
        };
        into_c_string(payload.to_string())
    })
}
