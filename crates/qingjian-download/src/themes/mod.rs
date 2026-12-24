//! 主题仓库的清单 `index.json`，缓存成 `theme-index.json`；怎么取见 [`crate::RemoteIndex`]。

mod entry;
mod index_file;
mod tag;

pub use entry::ThemeEntry;
pub use tag::ThemeTag;

use crate::{DownloadError, Listing, RemoteIndex, Repo};

pub type ThemeIndex = RemoteIndex<ThemeEntry>;

impl Listing for ThemeEntry {
    const REPO: Repo = Repo::Themes;

    const CACHE_FILE: &'static str = "theme-index.json";

    const WHAT: &'static str = "themes";

    fn parse(bytes: &[u8]) -> Result<Vec<Self>, DownloadError> {
        index_file::IndexFile::parse(bytes)
    }

    fn id(&self) -> &str {
        &self.id
    }
}
