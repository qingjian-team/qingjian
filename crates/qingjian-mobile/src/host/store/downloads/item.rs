//! 下载页里的一项。

use crate::host::store::downloads::state::DownloadState;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct DownloadItem {
    pub(in crate::host::store) id: String,
    pub(in crate::host::store) name: String,
    pub(in crate::host::store) glossary: bool,
    pub(in crate::host::store) language: String,
    pub(in crate::host::store) description: String,
    pub(in crate::host::store) author: String,
    pub(in crate::host::store) license: String,
    pub(in crate::host::store) bytes: u64,
    pub(in crate::host::store) state: DownloadState,
    pub(in crate::host::store) done: u64,
    pub(in crate::host::store) total: u64,
    pub(in crate::host::store) error: String,
}
