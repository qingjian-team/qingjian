//! 接口报错的中立形状：桌面从 async-openai 的错误转来，iOS 从 HTTP 状态码与响应原文造出来。

use serde_json::Value;

/// 报错原文最多留这么多字符：拿来找参数名，不需要整页 HTML。
const MESSAGE_CHARS: usize = 2000;

/// 接口拒绝一次请求时的信息。判断改写重发、账户失败都只看这几样。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApiFailure {
    /// HTTP 状态码；没拿到（回包不合 OpenAI 的错误结构等）时为 0。
    pub status: u16,

    /// 报错文字；报错体不是 JSON 时是原文。
    pub message: String,

    /// 报错里的 `code`（数字也转成文字）。
    pub code: Option<String>,

    /// 报错里的 `param`：被拒的是哪个参数。
    pub param: Option<String>,
}

impl ApiFailure {
    /// 从 HTTP 状态码与响应原文造：认 `{"error": {...}}`、`{"error": "..."}`，都不是就整段当报错文字。
    pub fn from_http(status: u16, body: &str) -> Self {
        let parsed: Option<Value> = serde_json::from_str(body).ok();
        let error = parsed.as_ref().and_then(|value| value.get("error"));
        let text = |value: Option<&Value>| match value {
            Some(Value::String(text)) => Some(text.clone()),
            Some(Value::Number(number)) => Some(number.to_string()),
            _ => None,
        };
        match error {
            Some(Value::Object(fields)) => Self {
                status,
                message: text(fields.get("message")).unwrap_or_default(),
                code: text(fields.get("code")),
                param: text(fields.get("param")),
            },
            Some(Value::String(message)) => Self {
                status,
                message: message.clone(),
                ..Self::default()
            },
            _ => Self {
                status,
                message: body.chars().take(MESSAGE_CHARS).collect(),
                ..Self::default()
            },
        }
    }

    /// 账户层面的失败：密钥无效（401）、余额不足（402）、没有权限（403）。充值或换配置之前每次都会一样失败。
    pub fn is_account_failure(&self) -> bool {
        matches!(self.status, 401..=403)
    }

    /// 是不是在说回复格式不支持。LM Studio 的报错体是 `{"error": "..."}` 字符串，只看文字与参数名。
    pub(super) fn rejects_reply_format(&self) -> bool {
        ["response_format", "json_object", "json_schema"]
            .iter()
            .any(|field| {
                self.message.contains(field)
                    || self
                        .param
                        .as_deref()
                        .is_some_and(|param| param.contains(field))
            })
    }

    /// 是不是「模型始终思考，不支持关闭」类：去掉关思考参数重试或许能通。
    /// 智谱的报错是中文（「该模型始终思考，不支持关闭思考」），z.ai 国际站可能给英文；温度之类的 1210 不能误伤。
    pub(super) fn rejects_thinking_control(&self) -> bool {
        matches!(self.status, 400 | 422)
            && (self.message.contains("思考")
                || self.message.to_lowercase().contains("always think"))
    }
}

#[cfg(feature = "network")]
impl From<&async_openai::error::OpenAIError> for ApiFailure {
    fn from(error: &async_openai::error::OpenAIError) -> Self {
        match error {
            async_openai::error::OpenAIError::ApiError(response) => Self {
                status: response.status_code.as_u16(),
                message: response.api_error.message.clone(),
                code: response.api_error.code.clone(),
                param: response.api_error.param.clone(),
            },
            // 不合 OpenAI 错误结构的报错体（LM Studio）落在反序列化失败里，原文只在错误信息中
            other => Self {
                message: other.to_string(),
                ..Self::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_shaped_errors_keep_their_fields() {
        let failure = ApiFailure::from_http(
            400,
            r#"{"error":{"message":"Unsupported parameter","param":"temperature","code":1210}}"#,
        );
        assert_eq!(failure.message, "Unsupported parameter");
        assert_eq!(failure.param.as_deref(), Some("temperature"));
        assert_eq!(failure.code.as_deref(), Some("1210"));
        assert!(!failure.is_account_failure());
        assert!(ApiFailure::from_http(402, "Insufficient Balance").is_account_failure());
    }

    /// 回归 #515：LM Studio 的字符串报错体能认出来，思考类报错不误判。
    #[test]
    fn format_rejection_is_detected_from_the_message() {
        let lm_studio = ApiFailure::from_http(
            400,
            r#"{"error":"'response_format.type' must be 'json_schema' or 'text'"}"#,
        );
        assert!(lm_studio.rejects_reply_format());
        let thinking = ApiFailure::from_http(400, "该模型始终思考，不支持关闭思考");
        assert!(!thinking.rejects_reply_format());
        assert!(thinking.rejects_thinking_control());
        // 温度报错同样走 1210，不能误判成思考拒绝
        let temperature = ApiFailure::from_http(400, "temperature参数非法：限制小数点[2]位");
        assert!(!temperature.rejects_thinking_control());
    }
}
