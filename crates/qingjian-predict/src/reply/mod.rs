//! 回复格式：要模型回 JSON 时怎么跟接口说。
//!
//! 各家 OpenAI 兼容接口认的 `response_format` 不一样：多数认 `json_object`（DeepSeek 只认它），
//! LM Studio 只认 `json_schema`，还有的本地服务两样都不认。先发 `json_object`，被拒就降一级重发，
//! [`ChatPolicy`](crate::chat::ChatPolicy) 记住降到哪一级，之后的请求直接用。

mod format;
mod schema;

pub use format::ReplyFormat;
pub use schema::ReplySchema;

use serde_json::{Value, json};

/// 不约束格式时，不少模型会把 JSON 包在 Markdown 代码块里，剥掉外层围栏。
pub fn unfenced(content: &str) -> &str {
    let trimmed = content.trim();
    let Some(inner) = trimmed
        .strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"))
    else {
        return trimmed;
    };
    // 开头围栏后面可能跟语言名（```json），到第一个换行为止都不是正文
    match inner.split_once('\n') {
        Some((_, body)) => body.trim(),
        None => inner.trim(),
    }
}

/// 只含给定字段、字段全部必填的对象。
pub fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> ReplySchema {
        ReplySchema::new(
            "test",
            object(json!({ "ok": { "type": "boolean" } }), &["ok"]),
        )
    }

    #[test]
    fn formats_fall_back_in_order_and_stop_at_unconstrained() {
        let mut format = ReplyFormat::JsonObject;
        let mut seen = vec![format];
        while let Some(next) = format.fallback() {
            format = next;
            seen.push(format);
        }
        assert_eq!(
            seen,
            [
                ReplyFormat::JsonObject,
                ReplyFormat::JsonSchema,
                ReplyFormat::Unconstrained
            ]
        );
        for format in seen {
            assert_eq!(ReplyFormat::from_index(format.index()), format);
        }
    }

    #[test]
    fn each_format_writes_its_own_response_format() {
        let mut body = json!({ "model": "m" });
        ReplyFormat::JsonObject.apply(&mut body, &schema());
        assert_eq!(body["response_format"], json!({ "type": "json_object" }));

        ReplyFormat::JsonSchema.apply(&mut body, &schema());
        assert_eq!(body["response_format"]["type"], "json_schema");
        assert_eq!(body["response_format"]["json_schema"]["name"], "test");
        assert_eq!(
            body["response_format"]["json_schema"]["schema"]["required"],
            json!(["ok"])
        );

        ReplyFormat::Unconstrained.apply(&mut body, &schema());
        assert!(body.get("response_format").is_none());
    }

    #[test]
    fn fenced_json_is_unwrapped() {
        assert_eq!(
            unfenced("```json\n{\"words\": []}\n```"),
            r#"{"words": []}"#
        );
        assert_eq!(unfenced("```\n{}\n```"), "{}");
        assert_eq!(unfenced("  {\"a\": 1}  "), r#"{"a": 1}"#);
    }
}
