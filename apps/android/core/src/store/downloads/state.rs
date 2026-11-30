//! 清单里一本在这台手机上的样子，壳按它决定右边那个按钮或进度。

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    Available,

    /// 排着队，前面的下完才轮到。
    Queued,

    Downloading,

    /// 下完、核对过，在解压换上。
    Installing,

    Installed,

    /// 装着旧版。
    Update,

    /// 格式比这一版输入法新：不给下，提示先更新输入法。
    NeedsApp,

    /// 上次下失败了，原因见 `error`。
    Failed,
}
