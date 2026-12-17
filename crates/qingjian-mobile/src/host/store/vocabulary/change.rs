//! 生词本里对一个词的改动。

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(in crate::host::store) enum VocabularyChange {
    Known { word: String, known: bool },
    Remove { word: String },
}
