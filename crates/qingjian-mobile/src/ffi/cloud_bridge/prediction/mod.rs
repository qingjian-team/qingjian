//! 云联想桥接：引擎只留最新一条请求，宿主取走请求去发，响应原文交回后在这里按共用规则收下、重发或作罢，
//! 引擎下一次轮询时拿到结果。

mod outbound;
mod predictor;
mod state;

pub(crate) use predictor::BridgePredictor;
pub(crate) use state::BridgePredictorState;
