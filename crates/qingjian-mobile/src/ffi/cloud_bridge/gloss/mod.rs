//! 云释义兜底桥接：引擎把要查的词排进队列，宿主取走请求去发，响应原文交回后在这里按共用规则收下、重发或作罢，
//! 引擎下一次查询时拿到结果。

mod filler;
mod outbound;
mod state;

pub(crate) use filler::BridgeGlossFiller;
pub(crate) use state::BridgeGlossState;
