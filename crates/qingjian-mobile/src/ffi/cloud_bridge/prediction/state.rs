//! `BridgePredictor` 与 `QjMobileHandle` 共享的队列状态。

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use qingjian_core::{Prediction, PredictionRequest};
use qingjian_predict::Suspension;
use qingjian_predict::chat::{ChatPolicy, prediction_reply};

use crate::cloud::PREDICT_PACING;
use crate::ffi::cloud_bridge::call::{CallFailure, CallStep, ChatCall};
use crate::ffi::cloud_bridge::prediction::outbound::BridgePredictionOutbound;

/// 结果收件箱最多留几条；引擎每次轮询都会取空，留多了也是过期结果。
const MAX_INBOX: usize = 8;

/// 已交给宿主、等回复的一条请求。
struct InFlight {
    request: PredictionRequest,
    call: ChatCall,
    /// 宿主按 `delay_ms` 等完、真发出去的时刻，算下一条的最短间隔用。
    sent_at: Instant,
}

/// `BridgePredictor` 与 `QjMobileHandle` 共享的队列状态。
pub(crate) struct BridgePredictorState {
    base_url: String,
    policy: Arc<ChatPolicy>,
    pub(super) pending: Option<PredictionRequest>,
    /// 最后一次有新请求进来的时刻，防抖从这里算。
    pub(super) changed: Instant,
    pub(super) cancelled: bool,
    /// 只留最新一条；解析回复要用它的上文与本地候选。
    in_flight: Option<InFlight>,
    /// 在途那条被接口拒了、已改写好，下次取请求时原样重发。
    resend: bool,
    /// 上一次真发请求的时刻。
    last_sent: Option<Instant>,
    /// 余额不足、密钥无效后的暂停。
    suspension: Suspension,
    pub(super) inbox: VecDeque<Prediction>,
}

impl BridgePredictorState {
    pub(super) fn new(base_url: &str, policy: Arc<ChatPolicy>) -> Self {
        Self {
            base_url: base_url.to_owned(),
            policy,
            pending: None,
            changed: Instant::now(),
            cancelled: false,
            in_flight: None,
            resend: false,
            last_sent: None,
            suspension: Suspension::default(),
            inbox: VecDeque::new(),
        }
    }

    /// 取出待发请求（[`BridgePredictionOutbound`] 的 JSON）或 `{"cancelled":true}`；没有返回 `None`。
    /// 暂停期间新请求直接丢掉。
    pub(crate) fn take_outbound_json(&mut self) -> Option<String> {
        let now = Instant::now();
        if let Some(request) = self.pending.take() {
            self.cancelled = false;
            self.resend = false;
            if self.suspension.active(now) {
                self.in_flight = None;
                return None;
            }
            let since_sent = self
                .last_sent
                .map(|sent| now.saturating_duration_since(sent));
            let delay = PREDICT_PACING.delay(request.manual, now - self.changed, since_sent);
            let call = ChatCall::new(
                Arc::clone(&self.policy),
                self.policy.prediction(&request),
                &self.base_url,
            );
            let outbound = outbound(request.sequence, delay, &call);
            self.in_flight = Some(InFlight {
                request,
                call,
                sent_at: now + delay,
            });
            return outbound;
        }
        if self.cancelled {
            self.cancelled = false;
            self.resend = false;
            self.in_flight = None;
            return Some(r#"{"cancelled":true}"#.to_owned());
        }
        if self.resend {
            self.resend = false;
            let in_flight = self.in_flight.as_mut()?;
            in_flight.sent_at = now;
            return outbound(in_flight.request.sequence, Duration::ZERO, &in_flight.call);
        }
        None
    }

    /// 收下宿主交回的响应（`status` 为 HTTP 状态码，没收到响应时为 0）；序号对不上（已被更新的请求顶掉）时忽略。
    /// 拿到结果返回 `true`；接口拒了能改写的地方时排好重发，宿主下次取请求就会拿到。
    pub(crate) fn push_response(&mut self, seq: u64, status: u16, response: &str) -> bool {
        let Some(in_flight) = self
            .in_flight
            .as_mut()
            .filter(|in_flight| in_flight.request.sequence == seq)
        else {
            return false;
        };
        self.last_sent = Some(in_flight.sent_at);
        match in_flight.call.feed(status, response) {
            CallStep::Resend => {
                self.resend = true;
                false
            }
            CallStep::Done(content) => {
                let reply = prediction_reply(&content, &in_flight.request);
                self.in_flight = None;
                if self.inbox.len() >= MAX_INBOX {
                    self.inbox.pop_front();
                }
                self.inbox.push_back(Prediction {
                    sequence: seq,
                    words: reply.words,
                    sentence: reply.sentence,
                });
                true
            }
            CallStep::Failed(failure) => {
                self.in_flight = None;
                self.suspension.record(
                    failure == CallFailure::Account,
                    &format!("HTTP {status}"),
                    Instant::now(),
                    "prediction",
                );
                false
            }
        }
    }
}

fn outbound(seq: u64, delay: Duration, call: &ChatCall) -> Option<String> {
    serde_json::to_string(&BridgePredictionOutbound {
        seq,
        delay_ms: delay.as_millis() as u64,
        request: call.request(),
    })
    .ok()
}
