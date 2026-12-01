//! 这次取清单走到哪了。

use crate::DownloadError;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Status {
    /// 还没开始取。
    #[default]
    Idle,

    Loading,

    /// 取到了，已存进缓存。
    Fetched,

    /// 没取到；手上有缓存时照样显示缓存的那份。
    Failed(DownloadError),
}
