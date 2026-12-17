//! 交给宿主去发的一批释义兜底请求。

use serde::Serialize;

use crate::ffi::cloud_bridge::call::CallRequest;

/// 交给宿主去发的一批释义兜底请求；响应按 `id` 交回。
#[derive(Debug, Serialize)]
pub(crate) struct BridgeGlossOutbound {
    pub id: u64,
    #[serde(flatten)]
    pub request: CallRequest,
}
