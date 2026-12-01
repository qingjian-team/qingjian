//! 「可下载的」一行。

use serde::Serialize;

use super::DownloadState;

#[derive(Debug, Serialize)]
pub struct DownloadItem {
    /// 清单 id，开始下、取消、删除都交它。
    pub id: String,

    pub name: String,

    /// 是释义表（列在「可下载的释义表」）还是附加词库。
    pub glossary: bool,

    /// 释义表的语言代码（`ja`），词库为空。
    pub language: String,

    pub description: String,

    pub author: String,

    pub license: String,

    /// 下载的大小（`.qjz`）。
    pub bytes: u64,

    pub state: DownloadState,

    /// 下着时已下好与总共的字节数，总数还不知道时为 0。
    pub done: u64,

    pub total: u64,

    /// 失败的原因：`network` / `corrupt` / `storage` / `newer`（壳按它说网络不通、文件不完整、存不下、要先更新）；没失败为空。
    pub error: String,
}
