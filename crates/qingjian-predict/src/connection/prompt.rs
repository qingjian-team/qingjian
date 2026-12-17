//! 测试连接发的那条最小请求：提示词、回复形状与 token 上限。

use crate::reply::{self, ReplySchema};

/// 系统提示：告诉模型这只是探活。
pub(crate) const SYSTEM_PROMPT: &str = "你是输入法的连通性测试。";

/// 用户消息：要一个固定的 JSON，回复越短越好。
pub(crate) const USER_PROMPT: &str = "回复 JSON 对象 {\"ok\": true}，不要别的内容。";

/// 回复 token 上限：只要几个字。
pub(crate) const MAX_TOKENS: u32 = 32;

/// 回复的 JSON 形状：`{"ok": true}`。
pub(crate) fn reply_schema() -> ReplySchema {
    ReplySchema::new(
        "connection_test",
        reply::object(serde_json::json!({ "ok": { "type": "boolean" } }), &["ok"]),
    )
}
