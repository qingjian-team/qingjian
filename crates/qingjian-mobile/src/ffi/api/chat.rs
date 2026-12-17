//! 不经句柄的一次请求（快捷翻译、测试连接）：宿主取请求去发，把状态码与响应原文交回，直到收下结果或作罢。
//! 被拒后的改写重发与同一服务的参数记忆和云联想共用一份规则。

use std::ffi::c_char;

use crate::ffi::c_str_opt;
use crate::ffi::cloud_bridge::QjChatCall;
use crate::ffi::guard::ffi_guard;

/// 开一次快捷翻译。原文去掉首尾空白后为空、或参数不是合法 UTF-8 时返回 null。
/// `source` 是语言对的另一端，与 `target` 相同或为空时不发；原文已是目标语言时模型改译成它。
/// 用完交给 [`qj_chat_free`]。
///
/// # Safety
/// 各参数若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_translate(
    base_url: *const c_char,
    model: *const c_char,
    text: *const c_char,
    source: *const c_char,
    target: *const c_char,
) -> *mut QjChatCall {
    ffi_guard("qj_chat_translate", || {
        let text = unsafe { c_str_opt(text) }.unwrap_or_default();
        let arg = |ptr| unsafe { c_str_opt(ptr) }.unwrap_or_default();
        QjChatCall::translate(arg(base_url), arg(model), text, arg(source), arg(target))
            .map_or(std::ptr::null_mut(), |call| Box::into_raw(Box::new(call)))
    })
}

/// 开一次测试连接。用完交给 [`qj_chat_free`]。
///
/// # Safety
/// 各参数若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_connection_test(
    base_url: *const c_char,
    model: *const c_char,
) -> *mut QjChatCall {
    ffi_guard("qj_chat_connection_test", || {
        let arg = |ptr| unsafe { c_str_opt(ptr) }.unwrap_or_default();
        Box::into_raw(Box::new(QjChatCall::connection_test(
            arg(base_url),
            arg(model),
        )))
    })
}

/// 现在该发的请求 `{"timeout_ms":…,"headers":{…},"body":"<HTTP 请求体>"}`；指针在下一次 [`qj_chat_feed`]
/// 或 [`qj_chat_free`] 之前有效。
///
/// # Safety
/// `call` 必须是 `qj_chat_*` 开出来、尚未释放的指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_request_json(call: *const QjChatCall) -> *const c_char {
    ffi_guard("qj_chat_request_json", || {
        unsafe { call.as_ref() }.map_or(std::ptr::null(), |call| call.request_json().as_ptr())
    })
}

/// 交回一次响应：`status` 是 HTTP 状态码，没收到响应（超时、断网）时传 0、`response` 放错误描述。
/// 返回 0 收下结果（[`qj_chat_result`]），1 请求已改写、照 [`qj_chat_request_json`] 重发，2 作罢（[`qj_chat_failure`]）。
///
/// # Safety
/// `call` 必须有效；`response` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_feed(
    call: *mut QjChatCall,
    status: u16,
    response: *const c_char,
) -> u8 {
    ffi_guard("qj_chat_feed", || {
        let Some(call) = (unsafe { call.as_mut() }) else {
            return 2;
        };
        call.feed(status, unsafe { c_str_opt(response) }.unwrap_or_default())
    })
}

/// 收下的结果：翻译是译文，测试连接是模型回的正文；没有时返回 null。指针在 [`qj_chat_free`] 之前有效。
///
/// # Safety
/// `call` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_result(call: *const QjChatCall) -> *const c_char {
    ffi_guard("qj_chat_result", || {
        unsafe { call.as_ref() }
            .and_then(QjChatCall::result)
            .map_or(std::ptr::null(), |text| text.as_ptr())
    })
}

/// 作罢的原因：1 密钥无效、余额不足或没有权限，2 其他 HTTP 错误或没收到响应，3 响应里没有正文，
/// 4 额度花在思考上没有正文，5 正文解析不出结果；没作罢为 0。
///
/// # Safety
/// `call` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_failure(call: *const QjChatCall) -> u8 {
    ffi_guard("qj_chat_failure", || {
        unsafe { call.as_ref() }.map_or(0, QjChatCall::failure_code)
    })
}

/// 释放一次请求；空指针忽略。
///
/// # Safety
/// `call` 必须是 `qj_chat_*` 开出来、尚未释放的指针。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_chat_free(call: *mut QjChatCall) {
    ffi_guard("qj_chat_free", || {
        if !call.is_null() {
            drop(unsafe { Box::from_raw(call) });
        }
    })
}
