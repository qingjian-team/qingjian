//! 生词本里的一个词。

use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct VocabularyWord {
    pub(in crate::host::store) word: String,
    pub(in crate::host::store) source: String,
    pub(in crate::host::store) example: String,
    pub(in crate::host::store) seen: u32,
    pub(in crate::host::store) committed: u32,
    pub(in crate::host::store) used: u32,
    pub(in crate::host::store) last: String,
    pub(in crate::host::store) known: bool,
    pub(in crate::host::store) fresh: bool,
    pub(in crate::host::store) level: String,
}
