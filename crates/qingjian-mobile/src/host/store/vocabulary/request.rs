//! 生词本页发来的请求。

use crate::host::store::vocabulary::change::VocabularyChange;
use crate::host::store::vocabulary::default_en;
use crate::host::store::vocabulary::filter::VocabularyFilter;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(in crate::host::store) struct VocabularyRequest {
    #[serde(default = "default_en")]
    pub(in crate::host::store) language: String,
    #[serde(default)]
    pub(in crate::host::store) filter: VocabularyFilter,
    #[serde(default)]
    pub(in crate::host::store) level: String,
    #[serde(default)]
    pub(in crate::host::store) search: String,
    #[serde(default)]
    pub(in crate::host::store) change: Option<VocabularyChange>,
}
