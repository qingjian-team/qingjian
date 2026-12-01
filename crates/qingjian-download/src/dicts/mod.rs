//! 词库仓库的清单 `index.json`，缓存成 `dict-index.json`；怎么取见 [`crate::RemoteIndex`]。

mod author;
mod entry;
mod index_file;
mod kind;

pub use author::{Author, is_safe_link};
pub use entry::DictEntry;
pub use kind::DictKind;

use crate::{DownloadError, Listing, RemoteIndex, Repo};

pub type DictIndex = RemoteIndex<DictEntry>;

pub type IndexState = crate::IndexState<DictEntry>;

impl Listing for DictEntry {
    const REPO: Repo = Repo::Dicts;

    const CACHE_FILE: &'static str = "dict-index.json";

    const WHAT: &'static str = "dictionaries";

    fn parse(bytes: &[u8]) -> Result<Vec<Self>, DownloadError> {
        index_file::IndexFile::parse(bytes)
    }

    fn id(&self) -> &str {
        &self.id
    }
}
