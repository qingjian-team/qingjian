//! 某一词汇等级的统计。

use serde::Serialize;

#[derive(Debug, Serialize)]
pub(in crate::host::store) struct StatsLevel {
    pub(in crate::host::store) name: String,
    pub(in crate::host::store) seen: u64,
    pub(in crate::host::store) familiar: u64,
    pub(in crate::host::store) total: u64,
}
