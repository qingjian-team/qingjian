//! 一项下载的状态。

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::host::store) enum DownloadState {
    Available,
    Queued,
    Downloading,
    Installing,
    Installed,
    Update,
    Failed,
    NeedsApp,
}
