//! 生词相关的统计。

use crate::host::store::stats::level::StatsLevel;
use qingjian_core::VocabularySummary;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct StatsVocabulary {
    pub(in crate::host::store) language: String,
    pub(in crate::host::store) seen: u64,
    pub(in crate::host::store) familiar: u64,
    pub(in crate::host::store) committed: u64,
    pub(in crate::host::store) used: u64,
    pub(in crate::host::store) new_this_week: u64,
    pub(in crate::host::store) levels: Vec<StatsLevel>,
}

impl StatsVocabulary {
    pub(in crate::host::store) fn new(language: &str, summary: VocabularySummary) -> Self {
        Self {
            language: language.to_owned(),
            seen: summary.seen,
            familiar: summary.familiar,
            committed: summary.committed,
            used: summary.used,
            new_this_week: summary.new_this_week,
            levels: summary
                .levels
                .into_iter()
                .map(|l| StatsLevel {
                    name: l.name,
                    seen: l.seen,
                    familiar: l.familiar,
                    total: l.total,
                })
                .collect(),
        }
    }
}
