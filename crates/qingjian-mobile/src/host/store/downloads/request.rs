//! 下载页发来的请求。

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub(in crate::host::store) struct DownloadRequest {
    #[serde(default)]
    pub(in crate::host::store) fetch: bool,
    #[serde(default)]
    pub(in crate::host::store) download: Option<String>,
    #[serde(default)]
    pub(in crate::host::store) cancel: Option<String>,
    #[serde(default)]
    pub(in crate::host::store) remove: Option<String>,
}
