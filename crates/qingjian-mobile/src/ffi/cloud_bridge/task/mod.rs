//! 不经句柄的一次请求（快捷翻译、测试连接），经 C ABI 交给宿主驱动。

mod kind;

use std::ffi::CString;

use qingjian_predict::chat::prediction_reply;

use crate::ffi::cloud_bridge::call::{CallFailure, CallStep, ChatCall, shared_policy};
use crate::ffi::cloud_bridge::task::kind::TaskKind;

/// 宿主驱动的一次请求：取 [`Self::request_json`] 去发，把状态码与响应原文交给 [`Self::feed`]，
/// 直到收下结果或作罢。
pub struct QjChatCall {
    call: ChatCall,
    kind: TaskKind,
    /// 现在该发的请求（`CallRequest` 的 JSON），重发时换成改写过的。
    request_json: CString,
    result: Option<CString>,
    failure: Option<CallFailure>,
}

impl QjChatCall {
    /// 快捷翻译。原文去掉首尾空白后为空时返回 `None`。`source` 是语言对的另一端，与 `target` 相同或为空时不发。
    pub(crate) fn translate(
        base_url: &str,
        model: &str,
        text: &str,
        source: &str,
        target: &str,
    ) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let request = TaskKind::translate_request(text, source, target);
        let policy = shared_policy(base_url, model);
        let attempt = policy.prediction(&request);
        Some(Self::new(
            ChatCall::new(policy, attempt, base_url),
            TaskKind::Translate(request),
        ))
    }

    /// 测试连接：一条最小请求，收到任何正文就算通。
    pub(crate) fn connection_test(base_url: &str, model: &str) -> Self {
        let policy = shared_policy(base_url, model);
        let attempt = policy.connection_test();
        Self::new(
            ChatCall::new(policy, attempt, base_url),
            TaskKind::ConnectionTest,
        )
    }

    fn new(call: ChatCall, kind: TaskKind) -> Self {
        let request_json = request_json(&call);
        Self {
            call,
            kind,
            request_json,
            result: None,
            failure: None,
        }
    }

    pub(crate) fn request_json(&self) -> &CString {
        &self.request_json
    }

    /// 收下一次响应：0 收下结果（[`Self::result`]），1 请求已改写、照 [`Self::request_json`] 重发，
    /// 2 作罢（原因见 [`Self::failure_code`]）。
    pub(crate) fn feed(&mut self, status: u16, response: &str) -> u8 {
        match self.call.feed(status, response) {
            CallStep::Resend => {
                self.request_json = request_json(&self.call);
                1
            }
            CallStep::Done(content) => {
                let result = match &self.kind {
                    TaskKind::Translate(request) => prediction_reply(&content, request).sentence,
                    TaskKind::ConnectionTest => Some(content),
                };
                match result.and_then(|text| CString::new(text).ok()) {
                    Some(text) => {
                        self.result = Some(text);
                        0
                    }
                    None => {
                        self.failure = Some(CallFailure::Unreadable);
                        2
                    }
                }
            }
            CallStep::Failed(failure) => {
                self.failure = Some(failure);
                2
            }
        }
    }

    pub(crate) fn result(&self) -> Option<&CString> {
        self.result.as_ref()
    }

    /// 作罢的原因（[`CallFailure`] 的值），没作罢为 0。
    pub(crate) fn failure_code(&self) -> u8 {
        self.failure.map_or(0, |failure| failure as u8)
    }
}

fn request_json(call: &ChatCall) -> CString {
    serde_json::to_string(&call.request())
        .ok()
        .and_then(|json| CString::new(json).ok())
        .unwrap_or_default()
}
