//! 生词本的筛选档位。

use crate::host::store::vocabulary::is_fresh;
use jiff::civil::Date;
use qingjian_learning::VocabularyEntry;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::host::store) enum VocabularyFilter {
    #[default]
    All,
    Fresh,
    Week,
    Known,
}

impl VocabularyFilter {
    pub(in crate::host::store) fn keeps(self, entry: &VocabularyEntry, recent_from: Date) -> bool {
        match self {
            Self::All => true,
            Self::Fresh => is_fresh(entry),
            Self::Week => entry.first >= recent_from,
            Self::Known => entry.known,
        }
    }
}
