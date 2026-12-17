//! 一次请求：请求体与它用的回复格式。

use serde_json::Value;

use crate::reply::{ReplyFormat, ReplySchema};

/// 一次请求：请求体，以及降级回复格式时要用的形状。由 [`ChatPolicy`](super::ChatPolicy) 造出、改写。
pub struct ChatAttempt {
    pub(super) body: Value,

    /// 这次请求的 `response_format` 在哪一级。
    pub(super) format: ReplyFormat,

    pub(super) schema: ReplySchema,
}

impl ChatAttempt {
    /// OpenAI 兼容 `/chat/completions` 的请求体，原样发出去。
    pub fn body(&self) -> &Value {
        &self.body
    }
}
