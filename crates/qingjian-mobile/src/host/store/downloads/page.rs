//! 下载页的返回内容。

use crate::host::store::downloads::item::DownloadItem;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct DownloadPage {
    pub(in crate::host::store) status: &'static str,
    pub(in crate::host::store) error: String,
    pub(in crate::host::store) items: Vec<DownloadItem>,
    pub(in crate::host::store) contribute_url: Option<String>,
    pub(in crate::host::store) installed: Vec<String>,
    pub(in crate::host::store) busy: bool,
}
