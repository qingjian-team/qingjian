//! 「可下载的」两组的内容：清单取得怎么样、每本的样子、刚装好的。

use serde::Serialize;

use super::DownloadItem;

#[derive(Debug, Serialize)]
pub struct DownloadPage {
    /// `idle` / `loading` / `fetched` / `failed`；没取到但有缓存时仍列缓存的那份。
    pub status: &'static str,

    /// 清单没取到的原因，取值同 [`super::DownloadItem::error`]。
    pub error: String,

    /// 清单里能列的，词库与释义表按清单顺序混在一起，壳按 `glossary` 分两组。
    pub items: Vec<DownloadItem>,

    /// 官网的词条投稿页；没有时为 `null`，壳不显示入口。
    pub contribute_url: Option<String>,

    /// 上次问过之后装好的 id：壳提示一声、通知输入法重挂。
    pub installed: Vec<String>,

    /// 有在下或排队的，壳隔一会儿再来取进度。
    pub busy: bool,
}
