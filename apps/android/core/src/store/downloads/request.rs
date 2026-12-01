//! 词库页「可下载的」两组交过来的请求：取清单、开始下、取消、删除装好的，都不带就只报现在的进度。

use serde::Deserialize;

/// `{"fetch":true}`、`{"download":"glossary-ja"}`、`{"cancel":"glossary-ja"}`、`{"remove":"glossary-ja"}`。
#[derive(Debug, Default, Deserialize)]
pub struct DownloadRequest {
    /// 重新取一次清单（进词库页、点「重试」时）。
    #[serde(default)]
    pub fetch: bool,

    /// 要下的清单 id；排着队的、在下的不重复加。
    #[serde(default)]
    pub download: Option<String>,

    #[serde(default)]
    pub cancel: Option<String>,

    /// 删掉装好的那一本的清单 id。
    #[serde(default)]
    pub remove: Option<String>,
}
