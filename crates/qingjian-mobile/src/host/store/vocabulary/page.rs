//! 生词本页的返回内容。

use crate::host::store::vocabulary::word::VocabularyWord;
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
pub(in crate::host::store) struct VocabularyPage {
    pub(in crate::host::store) seen: u64,
    pub(in crate::host::store) familiar: u64,
    pub(in crate::host::store) new_this_week: u64,
    pub(in crate::host::store) levels: Vec<String>,
    pub(in crate::host::store) matched: u64,
    pub(in crate::host::store) words: Vec<VocabularyWord>,
}
