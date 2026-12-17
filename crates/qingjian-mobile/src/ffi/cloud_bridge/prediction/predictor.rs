//! 挂入 `Engine` 的非阻塞云联想桥接实现。

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use qingjian_core::{Prediction, PredictionPolicy, PredictionRequest, Predictor};
use qingjian_predict::chat::ChatPolicy;

use crate::ffi::cloud_bridge::prediction::state::BridgePredictorState;

/// 挂入 `Engine` 的非阻塞云联想桥接实现。
pub(crate) struct BridgePredictor {
    policy: PredictionPolicy,
    state: Arc<Mutex<BridgePredictorState>>,
}

impl BridgePredictor {
    /// `base_url` 是接口地址，`chat` 是这个服务共用的请求规则。
    pub(crate) fn new(
        policy: PredictionPolicy,
        base_url: &str,
        chat: Arc<ChatPolicy>,
    ) -> (Self, Arc<Mutex<BridgePredictorState>>) {
        let state = Arc::new(Mutex::new(BridgePredictorState::new(base_url, chat)));
        (
            Self {
                policy,
                state: Arc::clone(&state),
            },
            state,
        )
    }
}

impl Predictor for BridgePredictor {
    fn policy(&self) -> PredictionPolicy {
        self.policy
    }

    fn submit(&mut self, request: PredictionRequest) {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.pending = Some(request);
        guard.changed = Instant::now();
        guard.cancelled = false;
    }

    fn cancel(&mut self) {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.pending = None;
        guard.cancelled = true;
    }

    fn poll(&mut self) -> Option<Prediction> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        guard.inbox.pop_front()
    }
}
