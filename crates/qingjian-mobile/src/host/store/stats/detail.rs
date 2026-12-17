//! 统计页的返回内容。

use crate::host::store::stats::count::StatsCount;
use crate::host::store::stats::day::StatsDay;
use crate::host::store::stats::vocabulary::StatsVocabulary;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct StatsDetail {
    pub(in crate::host::store) today: StatsCount,
    pub(in crate::host::store) recent: StatsCount,
    pub(in crate::host::store) month: StatsCount,
    pub(in crate::host::store) total: StatsCount,
    pub(in crate::host::store) hours: Vec<u64>,
    pub(in crate::host::store) hour: u8,
    pub(in crate::host::store) days: Vec<StatsDay>,
    pub(in crate::host::store) best_day: Option<StatsDay>,
    pub(in crate::host::store) active_days: u64,
    pub(in crate::host::store) average: u64,
    pub(in crate::host::store) today_speed: Option<f64>,
    pub(in crate::host::store) average_speed: Option<f64>,
    pub(in crate::host::store) first_choice_rate: Option<f64>,
    pub(in crate::host::store) clean_rate: Option<f64>,
    pub(in crate::host::store) keys_per_hanzi: Option<f64>,
    pub(in crate::host::store) vocabulary: Option<StatsVocabulary>,
}
