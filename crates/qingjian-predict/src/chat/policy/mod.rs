//! 一个服务的请求规则：拼请求体、被拒后怎么改写、从响应里取正文。

use std::sync::atomic::{AtomicU8, Ordering};

use qingjian_core::{Language, PredictionRequest};
use serde_json::{Value, json};

use crate::chat::attempt::ChatAttempt;
use crate::chat::failure::ApiFailure;
use crate::chat::parameters::RequestParameters;
use crate::chat::reply_error::ReplyError;
use crate::config::PredictConfig;
use crate::connection::prompt as connection_prompt;
use crate::gloss::prompt as gloss_prompt;
use crate::prompt::{self, MAX_TOKENS, TEMPERATURE};
use crate::reply::{self, ReplyFormat, ReplySchema};
use crate::thinking_switch::ThinkingSwitch;

/// 日志里的原始响应最多留这么多字符。
const LOGGED_RESPONSE_CHARS: usize = 2000;

/// 一个服务（接口地址 + 模型）的请求规则。被拒过的参数、降到哪一级的回复格式记在这里，
/// 同一个 `ChatPolicy` 发的后续请求直接用兼容写法，不用每次先挨拒再重试。
pub struct ChatPolicy {
    model: String,

    /// 推理强度，随请求发 `reasoning_effort`；`None` 表示不发。
    reasoning_effort: Option<&'static str>,

    /// 接口关思考用的是哪种参数（按接口地址定）。
    thinking_switch: ThinkingSwitch,

    /// 回复格式降到了哪一级（[`ReplyFormat::index`]）。
    reply_format: AtomicU8,

    /// 这个服务已拒绝的可选参数。
    parameters: RequestParameters,
}

impl ChatPolicy {
    /// `reasoning_effort` 是配置里的推理强度（`none` 关思考，留空不发）。
    pub fn new(base_url: &str, model: &str, reasoning_effort: &str) -> Self {
        Self {
            model: model.trim().to_owned(),
            reasoning_effort: parse_reasoning_effort(reasoning_effort),
            thinking_switch: ThinkingSwitch::for_url(base_url),
            reply_format: AtomicU8::new(ReplyFormat::JsonObject.index()),
            parameters: RequestParameters::default(),
        }
    }

    /// 按配置里的接口地址、模型与推理强度。
    pub fn for_config(config: &PredictConfig) -> Self {
        Self::new(&config.base_url, &config.model, &config.reasoning_effort)
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// 一问一答：系统提示 + 用户消息，要 `schema` 形状的 JSON 对象。
    pub(crate) fn attempt(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        schema: ReplySchema,
    ) -> ChatAttempt {
        let mut body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
            "max_tokens": max_tokens,
            "temperature": f64::from(TEMPERATURE),
        });
        if let (Some(effort), Some(fields)) = (self.reasoning_effort, body.as_object_mut()) {
            fields.insert("reasoning_effort".to_owned(), effort.into());
        }
        quantize_temperature(&mut body);
        if self.reasoning_effort == Some("none") {
            self.thinking_switch.disable(&mut body);
        }
        self.parameters.apply(&mut body);
        let format = ReplyFormat::from_index(self.reply_format.load(Ordering::Relaxed));
        format.apply(&mut body, &schema);
        ChatAttempt {
            body,
            format,
            schema,
        }
    }

    /// 云联想、问字与翻译的请求。
    pub fn prediction(&self, request: &PredictionRequest) -> ChatAttempt {
        self.attempt(
            prompt::system_prompt(request),
            &prompt::user_prompt(request),
            MAX_TOKENS,
            prompt::reply_schema(request),
        )
    }

    /// 释义兜底：一批同一学习语言的词。
    pub fn gloss(&self, language: Language, words: &[String]) -> ChatAttempt {
        self.attempt(
            gloss_prompt::system_prompt(language),
            &gloss_prompt::user_prompt(words),
            gloss_prompt::MAX_TOKENS,
            gloss_prompt::reply_schema(language),
        )
    }

    /// 测试连接：一条最小请求，回复越短越好。
    pub fn connection_test(&self) -> ChatAttempt {
        self.attempt(
            connection_prompt::SYSTEM_PROMPT,
            connection_prompt::USER_PROMPT,
            connection_prompt::MAX_TOKENS,
            connection_prompt::reply_schema(),
        )
    }

    /// 接口拒了这次请求：能改写就改写 `attempt` 并记住，返回 `true` 让调用方重发；改不了返回 `false`。
    /// 参数只删或改名，回复格式只降级，每次重试都实际改变请求，重试必然有尽头。
    /// 认证、限流、服务端错误与含糊的校验失败不改写。
    pub fn retry(&self, attempt: &mut ChatAttempt, failure: &ApiFailure) -> bool {
        if self.parameters.reject(failure, &mut attempt.body) {
            tracing::info!(model = %self.model, error = %failure.message, "Retrying after optional parameter rejection");
            return true;
        }
        // 「始终思考」的模型（如 GLM-5 系列）会拒绝关思考参数；去掉它按模型默认重试
        if failure.rejects_thinking_control() && strip_thinking_params(&mut attempt.body) {
            self.parameters.disable_thinking();
            tracing::info!(model = %self.model, error = %failure.message, "Model refuses to disable thinking; retrying without it");
            return true;
        }
        // 接口不认这一级的 response_format（LM Studio 不认 json_object）：降一级重试并记住
        if let Some(next) = attempt.format.fallback()
            && failure.rejects_reply_format()
        {
            tracing::info!(model = %self.model, error = %failure.message, from = ?attempt.format, to = ?next, "Reply format rejected; retrying one level down");
            attempt.format = next;
            next.apply(&mut attempt.body, &attempt.schema);
            self.reply_format.store(next.index(), Ordering::Relaxed);
            return true;
        }
        false
    }

    /// 从响应里取第一条非空正文，剥掉代码块围栏。各家字段写法不一（`service_tier` 取值、`role` 的位置），
    /// 这里只读正文与结束原因，别的字段一概不管。正文为空时把原始响应记进日志，
    /// 方便排查思考占满额度、模型名不对这类问题。
    pub fn content(&self, response: &Value) -> Result<String, ReplyError> {
        let choices = response
            .get("choices")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let cut_off = choices
            .iter()
            .any(|choice| choice.get("finish_reason").and_then(Value::as_str) == Some("length"));
        let content = choices
            .iter()
            .filter_map(|choice| choice.pointer("/message/content")?.as_str())
            .find(|content| !content.trim().is_empty());
        match content {
            Some(content) => {
                tracing::debug!(%content, "Model reply");
                Ok(reply::unfenced(content).to_owned())
            }
            None => {
                tracing::warn!(model = %self.model, response = %truncated(response), "Service reply has no content");
                Err(if cut_off {
                    ReplyError::BudgetExhausted
                } else {
                    ReplyError::Empty
                })
            }
        }
    }
}

/// 配置里的推理强度规范成接口认的写法；留空不发，认不得的值当留空并记一条警告。
fn parse_reasoning_effort(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "none" => Some("none"),
        "minimal" => Some("minimal"),
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" => Some("xhigh"),
        other => {
            tracing::warn!(value = other, "Unknown reasoning_effort; not sending it");
            None
        }
    }
}

/// 请求体里的温度修成两位小数。f32 一进 `serde_json::Value` 就按 f64 存，会带上精度尾巴
/// （0.3 → 0.300000011920929），智谱这类限制两位小数的接口直接 400（code 1210）。
/// 各家接口都不拒绝合法值的两位小数表示，统一修无副作用。
fn quantize_temperature(body: &mut Value) {
    let Some(fields) = body.as_object_mut() else {
        return;
    };
    let Some(t) = fields.get("temperature").and_then(Value::as_f64) else {
        return;
    };
    let rounded = (t * 100.0).round() / 100.0;
    fields.insert(
        "temperature".to_owned(),
        serde_json::Number::from_f64(rounded).into(),
    );
}

/// 去掉请求里所有关思考参数，交给模型默认行为。返回是否真去掉了什么。
fn strip_thinking_params(body: &mut Value) -> bool {
    body.as_object_mut().is_some_and(|fields| {
        let effort = fields.remove("reasoning_effort").is_some();
        let thinking = fields.remove("thinking").is_some();
        effort || thinking
    })
}

fn truncated(response: &Value) -> String {
    let text = response.to_string();
    match text.char_indices().nth(LOGGED_RESPONSE_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

#[cfg(test)]
mod tests;
