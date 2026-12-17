//! 词库页里的一条词库。

use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct DictionaryEntry {
    pub(in crate::host::store) id: String,
    pub(in crate::host::store) name: String,
    pub(in crate::host::store) license: String,
    pub(in crate::host::store) entries: usize,
    pub(in crate::host::store) downloaded: bool,
}
