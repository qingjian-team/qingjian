//! CoreText 系统回退查到的字体（macOS 缺字时按需加载，或交给 CoreText 画 `hvgl` 字）。

use std::path::PathBuf;

pub(crate) struct SystemFallbackFont {
    pub(crate) family: String,

    /// 字体文件路径；CoreText 不给路径时为 `None`，只能交给 CoreText 画。
    pub(crate) path: Option<PathBuf>,
}
