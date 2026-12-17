//! 交给宿主去发的一条云联想请求。

use serde::Serialize;

use crate::ffi::cloud_bridge::call::CallRequest;

/// 交给宿主去发的一条云联想请求：等 `delay_ms` 再发（防抖与最短间隔已算好），
/// 期间来了更新的请求就作废这条。响应按 `seq` 交回。
#[derive(Debug, Serialize)]
pub(crate) struct BridgePredictionOutbound {
    pub seq: u64,
    pub delay_ms: u64,
    #[serde(flatten)]
    pub request: CallRequest,
}
