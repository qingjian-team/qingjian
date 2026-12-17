//! 词库页的返回内容。

use crate::host::store::dictionaries::entry::DictionaryEntry;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct DictionaryPage {
    pub(in crate::host::store) domains: Vec<DictionaryEntry>,
    pub(in crate::host::store) imported: Vec<DictionaryEntry>,
    pub(in crate::host::store) message: String,
}
