//! 一段时间内的上屏计数。

use qingjian_core::Usage;
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
pub(in crate::host::store) struct StatsCount {
    pub(in crate::host::store) hanzi: u64,
    pub(in crate::host::store) english: u64,
}

impl From<Usage> for StatsCount {
    fn from(usage: Usage) -> Self {
        Self {
            hanzi: usage.hanzi,
            english: usage.english_words,
        }
    }
}
