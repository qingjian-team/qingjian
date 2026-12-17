//! `BridgeGlossFiller` 与 `QjMobileHandle` 共享的释义兜底队列。

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use qingjian_core::{FilledGloss, Language};
use qingjian_predict::Suspension;
use qingjian_predict::chat::{ChatPolicy, gloss_reply};

use crate::ffi::cloud_bridge::call::{CallFailure, CallStep, ChatCall};
use crate::ffi::cloud_bridge::gloss::outbound::BridgeGlossOutbound;

/// 已交给宿主、等回复的一批。
struct InFlight {
    id: u64,
    language: Language,
    words: Vec<String>,
    call: ChatCall,
}

/// `BridgeGlossFiller` 与 `QjMobileHandle` 共享的释义兜底队列。
pub(crate) struct BridgeGlossState {
    base_url: String,
    policy: Arc<ChatPolicy>,
    pub(super) pending: VecDeque<(Language, String)>,
    pub(super) seen: HashSet<(Language, String)>,
    /// 只留最新一批，失败的词不再重问（`seen` 里已有）。
    in_flight: Option<InFlight>,
    /// 在途那批被接口拒了、已改写好，下次取请求时原样重发。
    resend: bool,
    next_id: u64,
    /// 余额不足、密钥无效后的暂停。
    suspension: Suspension,
    pub(super) inbox: Vec<FilledGloss>,
}

impl BridgeGlossState {
    pub(super) fn new(base_url: &str, policy: Arc<ChatPolicy>) -> Self {
        Self {
            base_url: base_url.to_owned(),
            policy,
            pending: VecDeque::new(),
            seen: HashSet::new(),
            in_flight: None,
            resend: false,
            next_id: 0,
            suspension: Suspension::default(),
            inbox: Vec::new(),
        }
    }

    /// 取出一批同一学习语言的词（最多 `max_batch` 个），返回 [`BridgeGlossOutbound`] 的 JSON；
    /// 别的语言的词留在队列里等下一批。队列空、或暂停中返回 `None`。
    pub(crate) fn take_request_json(&mut self, max_batch: usize) -> Option<String> {
        if self.resend {
            self.resend = false;
            let in_flight = self.in_flight.as_ref()?;
            return outbound(in_flight.id, &in_flight.call);
        }
        let language = self.pending.front()?.0;
        if self.suspension.active(Instant::now()) {
            return None;
        }
        let mut words = Vec::new();
        let mut rest = VecDeque::with_capacity(self.pending.len());
        for (item_language, word) in self.pending.drain(..) {
            if item_language == language && words.len() < max_batch.max(1) {
                words.push(word);
            } else {
                rest.push_back((item_language, word));
            }
        }
        self.pending = rest;
        self.next_id += 1;
        let call = ChatCall::new(
            Arc::clone(&self.policy),
            self.policy.gloss(language, &words),
            &self.base_url,
        );
        let json = outbound(self.next_id, &call);
        self.in_flight = Some(InFlight {
            id: self.next_id,
            language,
            words,
            call,
        });
        json
    }

    /// 收下宿主交回的响应（`status` 为 HTTP 状态码，没收到响应时为 0），解析出的释义放进收件箱，返回条数；
    /// 编号对不上返回 0。接口拒了能改写的地方时排好重发，宿主下次取请求就会拿到。
    pub(crate) fn push_response(&mut self, id: u64, status: u16, response: &str) -> usize {
        let Some(in_flight) = self
            .in_flight
            .as_mut()
            .filter(|in_flight| in_flight.id == id)
        else {
            return 0;
        };
        match in_flight.call.feed(status, response) {
            CallStep::Resend => {
                self.resend = true;
                0
            }
            CallStep::Done(content) => {
                let filled = gloss_reply(&content, in_flight.language, &in_flight.words);
                self.in_flight = None;
                let count = filled.len();
                self.inbox.extend(filled);
                count
            }
            CallStep::Failed(failure) => {
                self.in_flight = None;
                self.suspension.record(
                    failure == CallFailure::Account,
                    &format!("HTTP {status}"),
                    Instant::now(),
                    "gloss",
                );
                0
            }
        }
    }
}

fn outbound(id: u64, call: &ChatCall) -> Option<String> {
    serde_json::to_string(&BridgeGlossOutbound {
        id,
        request: call.request(),
    })
    .ok()
}
