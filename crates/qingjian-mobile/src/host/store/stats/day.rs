//! 某一天的统计。

use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct StatsDay {
    pub(in crate::host::store) date: String,
    pub(in crate::host::store) hanzi: u64,
}
