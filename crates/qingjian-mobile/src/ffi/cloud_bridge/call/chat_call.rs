//! 一次交给宿主收发的请求，被拒后按规则改写重发。

use std::sync::Arc;

use qingjian_predict::chat::{ApiFailure, ChatAttempt, ChatPolicy, ReplyError, extra_headers};
use serde_json::Value;

use crate::cloud::TIMEOUT;
use crate::ffi::cloud_bridge::call::failure::CallFailure;
use crate::ffi::cloud_bridge::call::request::CallRequest;
use crate::ffi::cloud_bridge::call::step::CallStep;

/// 一次交给宿主收发的请求。
pub(crate) struct ChatCall {
    policy: Arc<ChatPolicy>,
    attempt: ChatAttempt,
    base_url: String,
}

impl ChatCall {
    pub(crate) fn new(policy: Arc<ChatPolicy>, attempt: ChatAttempt, base_url: &str) -> Self {
        Self {
            policy,
            attempt,
            base_url: base_url.trim().to_owned(),
        }
    }

    /// 现在该发的请求（重发时是改写过的）。
    pub(crate) fn request(&self) -> CallRequest {
        CallRequest {
            timeout_ms: TIMEOUT.as_millis() as u64,
            headers: extra_headers(&self.base_url).into_iter().collect(),
            body: self.attempt.body().to_string(),
        }
    }

    /// 收下宿主交回的响应。`status` 是 HTTP 状态码，没收到响应（超时、断网）时传 0，`response` 放错误描述。
    pub(crate) fn feed(&mut self, status: u16, response: &str) -> CallStep {
        if (200..300).contains(&status) {
            let Ok(response) = serde_json::from_str::<Value>(response) else {
                tracing::warn!(model = %self.policy.model(), "Service reply is not JSON");
                return CallStep::Failed(CallFailure::Empty);
            };
            return match self.policy.content(&response) {
                Ok(content) => CallStep::Done(content),
                Err(ReplyError::Empty) => CallStep::Failed(CallFailure::Empty),
                Err(ReplyError::BudgetExhausted) => CallStep::Failed(CallFailure::BudgetExhausted),
            };
        }
        let failure = ApiFailure::from_http(status, response);
        if self.policy.retry(&mut self.attempt, &failure) {
            return CallStep::Resend;
        }
        if failure.is_account_failure() {
            return CallStep::Failed(CallFailure::Account);
        }
        tracing::warn!(model = %self.policy.model(), status, error = %failure.message, "Cloud request failed");
        CallStep::Failed(CallFailure::Http)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(base_url: &str) -> ChatCall {
        let policy = Arc::new(ChatPolicy::new(base_url, "m", "none"));
        let attempt = policy.connection_test();
        ChatCall::new(policy, attempt, base_url)
    }

    #[test]
    fn rejected_parameters_are_rewritten_and_resent() {
        let mut call = call("https://api.deepseek.com");
        let rejection = json!({ "error": {
            "message": "Unsupported parameter: 'temperature' is not supported with this model.",
            "param": "temperature", "code": "unsupported_parameter"
        } });
        assert_eq!(call.feed(400, &rejection.to_string()), CallStep::Resend);
        let body: Value = serde_json::from_str(&call.request().body).unwrap();
        assert!(body.get("temperature").is_none());

        let reply = json!({ "choices": [{ "message": { "content": "{\"ok\":true}" } }] });
        assert_eq!(
            call.feed(200, &reply.to_string()),
            CallStep::Done(r#"{"ok":true}"#.to_owned())
        );
    }

    #[test]
    fn failures_are_classified_for_the_host() {
        let mut call = call("https://api.deepseek.com");
        assert_eq!(
            call.feed(402, "Insufficient Balance"),
            CallStep::Failed(CallFailure::Account)
        );
        assert_eq!(
            call.feed(0, "timed out"),
            CallStep::Failed(CallFailure::Http)
        );
        let thinking =
            json!({ "choices": [{ "message": { "content": "" }, "finish_reason": "length" }] });
        assert_eq!(
            call.feed(200, &thinking.to_string()),
            CallStep::Failed(CallFailure::BudgetExhausted)
        );
    }

    #[test]
    fn opencode_requests_carry_the_session_header() {
        assert!(
            call("https://opencode.ai/zen/go/v1")
                .request()
                .headers
                .contains_key("x-opencode-session")
        );
        assert!(
            call("https://api.deepseek.com")
                .request()
                .headers
                .is_empty()
        );
    }
}
