//! 云联想、释义兜底、快捷翻译与语音的出口。配置是 [`CloudSettings`] / [`VoiceSettings`] 的 JSON
//! （含解好的密钥，密钥由 ArkTS 侧从 Asset Store Kit 解出），只在内存里过一下，不进日志。
//! 出口语义对齐安卓 `jni/cloud.rs` 与 `jni/voice.rs`；拦 panic，失败返回 null / 0。

use std::os::raw::{c_char, c_int};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use serde::Serialize;

use qingjian_shell::options::learning_language;
use qingjian_shell::{CloudSettings, VoiceSettings};

use crate::out::{c_str, catch, handle_of, operate};

/// 「测试连接」的结果。
#[derive(Serialize)]
struct TestOutcome {
    ok: bool,

    /// 给用户看的一句话。
    message: String,
}

/// `settings` 指针为 null 表示没配（断开 / 关掉）。
fn settings_of<T: serde::de::DeserializeOwned>(ptr: *const c_char) -> Option<T> {
    let json = catch(|| c_str(ptr)).flatten()?;
    serde_json::from_str(&json).ok()
}

/// 接上（`settings` 非 null）或断开云端；返回接没接上。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_cloud(handle: i64, settings: *const c_char) -> c_int {
    let settings = settings_of::<CloudSettings>(settings);
    catch(|| handle_of(handle).map(|h| h.session.set_cloud(settings.as_ref())))
        .flatten()
        .map(i32::from)
        .unwrap_or(0)
}

/// 开（`settings` 非 null）或关释义兜底；返回开没开上。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_gloss_fill(handle: i64, settings: *const c_char) -> c_int {
    let settings = settings_of::<CloudSettings>(settings);
    catch(|| handle_of(handle).map(|h| h.session.set_gloss_fill(settings.as_ref())))
        .flatten()
        .map(i32::from)
        .unwrap_or(0)
}

/// 发一条翻译请求；没接云端或文字为空返回 0。
#[unsafe(no_mangle)]
pub extern "C" fn qj_translate(handle: i64, text: *const c_char) -> c_int {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => catch(|| handle_of(handle).map(|h| h.session.translate(&text)))
            .flatten()
            .map(i32::from)
            .unwrap_or(0),
        None => 0,
    }
}

/// 取译文：null 是还没到，空串是模型没给出内容。
#[unsafe(no_mangle)]
pub extern "C" fn qj_poll_translation(handle: i64) -> *mut c_char {
    catch(|| handle_of(handle).and_then(|h| h.session.poll_translation()))
        .flatten()
        .map(crate::out::to_ptr)
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "C" fn qj_cancel_translation(handle: i64) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.cancel_translation();
        }
    }));
}

/// 浮动编辑框（快捷翻译、常用语编辑）开着时关输入统计。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_metered(handle: i64, metered: c_int) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.set_metered(metered != 0);
        }
    }));
}

/// 测试连接：阻塞到有结果（请求有超时），ArkTS 在后台线程调。回 `{ok, message}` 的 JSON。
#[unsafe(no_mangle)]
pub extern "C" fn qj_cloud_test(settings: *const c_char) -> *mut c_char {
    let settings = settings_of::<CloudSettings>(settings);
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| match &settings {
        Some(settings) => qingjian_shell::test_connection(settings),
        None => Err("配置读不出来".to_owned()),
    }))
    .unwrap_or_else(|_| Err("测试时出错了".to_owned()));
    let outcome = match outcome {
        Ok(message) => TestOutcome { ok: true, message },
        Err(message) => TestOutcome { ok: false, message },
    };
    match serde_json::to_string(&outcome) {
        Ok(json) => crate::out::to_ptr(json),
        Err(_) => std::ptr::null_mut(),
    }
}

/// 这段组句的光标前后文（云联想用），壳在每段组句开头交一次。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_surrounding(handle: i64, before: *const c_char, after: *const c_char) {
    let text = catch(|| Some((c_str(before)?, c_str(after)?)));
    let Some(Some((before, after))) = text else {
        return;
    };
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.set_surrounding(before, after);
        }
    }));
}

/// 取回云联想结果：插进候选后的一帧 JSON；没有新结果为 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_poll_prediction(handle: i64) -> *mut c_char {
    catch(|| {
        handle_of(handle)
            .and_then(|h| h.poll_prediction())
            .map(crate::out::frame_json)
    })
    .flatten()
    .map(crate::out::to_ptr)
    .unwrap_or(std::ptr::null_mut())
}

/// 「青简翻译」用的句柄：轻量 Engine（`assemble_translation`），只做翻译，用完 destroy。
/// `language` 是学习语言的代码（`off` 译成英语）；失败返回 0。
#[unsafe(no_mangle)]
pub extern "C" fn qj_create_translation(
    data_dir: *const c_char,
    user_dir: *const c_char,
    language: *const c_char,
) -> i64 {
    let parts = catch(|| Some((c_str(data_dir)?, c_str(user_dir)?, c_str(language)?)));
    let Some(Some((data_dir, user_dir, language))) = parts else {
        return 0;
    };
    catch(|| {
        let (data_dir, user_dir) = (PathBuf::from(data_dir), PathBuf::from(user_dir));
        let language = learning_language(&language);
        qingjian_shell::assemble_translation(&data_dir, &user_dir, language)
            .ok()
            .map(|engine| {
                let session = qingjian_shell::Session::new(
                    engine,
                    data_dir.join("wubi86.qj"),
                    data_dir,
                    user_dir,
                );
                Box::into_raw(Box::new(qingjian_shell::handle::Handle::new(session))) as i64
            })
    })
    .flatten()
    .unwrap_or(0)
}

// ---------- 语音 ----------

/// 识别出的一段文字上屏，回上屏之后的一帧。
#[unsafe(no_mangle)]
pub extern "C" fn qj_commit_voice(handle: i64, text: *const c_char) -> *mut c_char {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => operate(handle, |session| session.commit_voice(&text)),
        None => std::ptr::null_mut(),
    }
}

/// Rust 侧的识别方能不能用。
#[unsafe(no_mangle)]
pub extern "C" fn qj_voice_available(handle: i64) -> c_int {
    catch(|| handle_of(handle).map(|h| i32::from(h.session.voice_available())))
        .flatten()
        .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn qj_voice_start(handle: i64, sample_rate: c_int) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session
                .voice_start(u32::try_from(sample_rate).unwrap_or(16_000));
        }
    }));
}

/// 一截录音：单声道 16 位 PCM（`samples` / `len` 是 i16 数组）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_voice_feed(handle: i64, samples: *const i16, len: c_int) {
    if samples.is_null() || len <= 0 {
        return;
    }
    let buffer: Vec<i16> = unsafe { std::slice::from_raw_parts(samples, len as usize) }.to_vec();
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.voice_feed(&buffer);
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn qj_voice_finish(handle: i64) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.voice_finish();
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn qj_voice_cancel(handle: i64) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.voice_cancel();
        }
    }));
}

/// 取一件识别的事（[`qingjian_shell::frame::VoiceEvent`] 的 JSON），没有为 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_poll_voice(handle: i64) -> *mut c_char {
    let event = catch(|| handle_of(handle).and_then(|h| h.session.poll_voice())).flatten();
    match event {
        Some(event) => {
            let json = serde_json::to_string(&qingjian_shell::frame::VoiceEvent::from(event)).ok();
            json.map(crate::out::to_ptr).unwrap_or(std::ptr::null_mut())
        }
        None => std::ptr::null_mut(),
    }
}

/// 按「语音识别」设置换识别方（`settings` 为 null 是没配）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_voice(handle: i64, settings: *const c_char) {
    let settings = settings_of::<VoiceSettings>(settings);
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle_of(handle) {
            h.session.set_voice(settings.as_ref());
        }
    }));
}

/// 「语音识别」页的测试连接：阻塞到有结果，ArkTS 在后台线程调。回 `{ok, message}` 的 JSON。
#[unsafe(no_mangle)]
pub extern "C" fn qj_voice_test(settings: *const c_char) -> *mut c_char {
    let settings = settings_of::<VoiceSettings>(settings);
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| match &settings {
        Some(settings) => qingjian_shell::test_voice(settings),
        None => Err("配置读不出来".to_owned()),
    }))
    .unwrap_or_else(|_| Err("测试时出错了".to_owned()));
    let (ok, message) = match outcome {
        Ok(message) => (true, message),
        Err(message) => (false, message),
    };
    let json = serde_json::json!({ "ok": ok, "message": message }).to_string();
    crate::out::to_ptr(json)
}
