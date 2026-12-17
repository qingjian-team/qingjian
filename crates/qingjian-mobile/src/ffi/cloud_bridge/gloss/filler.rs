//! 挂入 `Engine` 的非阻塞释义兜底桥接实现。

use std::sync::{Arc, Mutex, PoisonError};

use qingjian_core::{FilledGloss, GlossFiller, Language};
use qingjian_predict::chat::ChatPolicy;

use crate::ffi::cloud_bridge::gloss::state::BridgeGlossState;

/// 释义去重缓存上限，避免长会话无限增长。
const MAX_SEEN_GLOSSES: usize = 2048;

/// 挂入 `Engine` 的非阻塞释义兜底桥接实现。
pub(crate) struct BridgeGlossFiller {
    state: Arc<Mutex<BridgeGlossState>>,
}

impl BridgeGlossFiller {
    /// `base_url` 是接口地址，`chat` 是这个服务共用的请求规则。
    pub(crate) fn new(
        base_url: &str,
        chat: Arc<ChatPolicy>,
    ) -> (Self, Arc<Mutex<BridgeGlossState>>) {
        let state = Arc::new(Mutex::new(BridgeGlossState::new(base_url, chat)));
        (
            Self {
                state: Arc::clone(&state),
            },
            state,
        )
    }
}

impl GlossFiller for BridgeGlossFiller {
    fn request(&mut self, language: Language, word: &str) {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (language, trimmed.to_owned());
        if guard.seen.contains(&key) {
            return;
        }
        if guard.seen.len() >= MAX_SEEN_GLOSSES {
            guard.seen.clear();
        }
        guard.seen.insert(key.clone());
        if guard.pending.len() >= 128 {
            guard.pending.pop_front();
        }
        guard.pending.push_back(key);
    }

    fn poll(&mut self) -> Vec<FilledGloss> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut guard.inbox)
    }
}
