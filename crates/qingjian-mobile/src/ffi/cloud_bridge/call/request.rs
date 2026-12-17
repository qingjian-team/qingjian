//! 交给宿主去发的请求：超时、额外请求头与请求体。

use std::collections::BTreeMap;

use serde::Serialize;

/// 交给宿主去发的请求。宿主把 `body` 原样作 HTTP 请求体，`headers` 逐个加上。
#[derive(Debug, Serialize)]
pub(crate) struct CallRequest {
    pub timeout_ms: u64,
    pub headers: BTreeMap<&'static str, String>,
    pub body: String,
}
