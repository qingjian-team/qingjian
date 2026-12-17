//! 后台线程：合并请求、防抖、限频、查缓存、发网络请求、回结果。

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use qingjian_core::{Prediction, PredictionKind, PredictionRequest};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::{AbortHandle, JoinSet};

use crate::prompt::Reply;

use crate::cache::PredictionCache;
use crate::chat_client::ChatClient;
use crate::error::PredictError;
use crate::pacing::Pacing;
use crate::suspension::Suspension;

#[cfg(test)]
mod tests;

/// 缓存条数。
const CACHE_CAPACITY: usize = 64;

pub struct Worker {
    /// 请求入口。主线程 drop 掉发送端后线程自然退出。
    requests: UnboundedReceiver<Option<PredictionRequest>>,

    /// 结果出口。
    responses: Sender<Prediction>,

    /// 网络客户端。
    client: ChatClient,

    /// 防抖与最短间隔。
    pacing: Pacing,

    /// 结果缓存。
    cache: PredictionCache,

    /// 余额不足、密钥无效后的暂停。
    suspension: Suspension,
}

/// 缓存里存的是解析后的回复。
type Cached = Reply;

fn request_slot(kind: PredictionKind) -> usize {
    match kind {
        PredictionKind::CandidateTranslation => 0,
        PredictionKind::Translate => 1,
        PredictionKind::Compose | PredictionKind::Question => 2,
    }
}

impl Worker {
    pub fn new(
        requests: UnboundedReceiver<Option<PredictionRequest>>,
        responses: Sender<Prediction>,
        client: ChatClient,
        debounce: Duration,
        min_interval: Duration,
    ) -> Self {
        Self {
            requests,
            responses,
            client,
            pacing: Pacing {
                debounce,
                min_interval,
            },
            cache: PredictionCache::with_capacity(CACHE_CAPACITY),
            suspension: Suspension::default(),
        }
    }

    /// 阻塞运行直到发送端全部关闭。
    pub fn run(mut self) -> Result<(), PredictError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(self.run_async());
        Ok(())
    }

    async fn run_async(&mut self) {
        // 每类最多一条在途、一条待发；组句与问字共享槽位，独立翻译不因继续输入而取消。
        let mut pending: [Option<PredictionRequest>; 3] = [None, None, None];
        let mut active: [Option<(AbortHandle, bool)>; 3] = [None, None, None];
        let mut jobs: JoinSet<(PredictionRequest, Result<Cached, PredictError>, Instant)> =
            JoinSet::new();
        let mut last_sent: Option<Instant> = None;
        let mut changed = Instant::now();
        loop {
            let mut ready = pending
                .iter()
                .zip(&active)
                .filter_map(|(request, task)| request.as_ref().filter(|_| task.is_none()))
                .peekable();
            let has_ready = ready.peek().is_some();
            let mut delay = Duration::ZERO;
            for request in ready {
                let since_sent = last_sent
                    .filter(|_| self.cache.get(&PredictionCache::key(request)).is_none())
                    .map(|sent| sent.elapsed());
                delay = delay.max(
                    self.pacing
                        .delay(request.manual, changed.elapsed(), since_sent),
                );
            }
            tokio::select! {
            biased;
            message = self.requests.recv() => {
                let Some(message) = message else { return };
                let cancel_composition = match message {
                    Some(request) => {
                        let slot = request_slot(request.kind);
                        pending[slot] = Some(request);
                        changed = Instant::now();
                        slot == 2
                    }
                    None => {
                        // None 沿用清空全部待发请求的语义，但不撤销已发出的独立翻译。
                        pending = [None, None, None];
                        true
                    }
                };
                if cancel_composition && let Some((handle, obsolete)) = &mut active[2] {
                    *obsolete = true;
                    handle.abort();
                }
            }
            result = jobs.join_next(), if !jobs.is_empty() => {
                match result.expect("nonempty prediction tasks") {
                    Ok((request, reply, start)) => {
                        let slot = request_slot(request.kind);
                        let (_, obsolete) = active[slot].take().expect("active prediction task");
                        if !obsolete {
                            self.finish(&request, reply, start);
                        }
                    }
                    Err(error) => {
                        assert!(error.is_cancelled(), "prediction task panicked: {error}");
                        for entry in &mut active {
                            if entry
                                .as_ref()
                                .is_some_and(|(handle, _)| handle.id() == error.id())
                            {
                                *entry = None;
                            }
                        }
                    }
                }
            }

            _ = tokio::time::sleep(delay), if has_ready => {
                let start = Instant::now();
                for slot in 0..pending.len() {
                    // abort 之后仍等 JoinSet 确认旧 future 已丢弃，不叠发同类付费调用。
                    if active[slot].is_some() {
                        continue;
                    }
                    let Some(request) = pending[slot].take() else {
                        continue;
                    };
                    if let Some(reply) = self.cache.get(&PredictionCache::key(&request)) {
                        tracing::debug!(sequence = request.sequence, kind = ?request.kind, "Prediction cache hit");
                        self.reply(request.sequence, reply.clone());
                    } else if self.suspension.active(start) {
                        self.give_up(&request);
                    } else {
                        let client = self.client.clone();
                        let handle = jobs.spawn(async move {
                            let reply = client.complete(&request).await;
                            (request, reply, start)
                        });
                        active[slot] = Some((handle, false));
                        // 取消与失败也消耗间隔；缓存命中不推迟下次网络请求。
                        last_sent = Some(start);
                    }
                }
            }
            }
        }
    }

    fn finish(
        &mut self,
        request: &PredictionRequest,
        result: Result<Cached, PredictError>,
        started: Instant,
    ) {
        match result {
            Ok(reply) => {
                tracing::info!(
                    sequence = request.sequence,
                    elapsed_ms = started.elapsed().as_millis(),
                    words = reply.words.len(),
                    sentence = reply.sentence.is_some(),
                    "Prediction done"
                );
                // 空回复不进缓存：模型偶尔什么都不给（问字尤其），缓存住就等于这个问题以后永远没答案，
                // 用户重打一遍也只会命中缓存（2026-09-07 `?mumumu` 就是这么卡住的）
                if !reply.is_empty() {
                    self.cache
                        .insert(PredictionCache::key(request), reply.clone());
                }
                self.reply(request.sequence, reply);
            }
            Err(error) => {
                if !self.suspension.record(
                    error.is_account_failure(),
                    &error,
                    Instant::now(),
                    "prediction",
                ) {
                    tracing::warn!(sequence = request.sequence, %error, "Prediction failed");
                }
                self.give_up(request);
            }
        }
    }

    /// 没问成（出错、暂停中）：翻译是用户点了在等的，回一条空结果让壳当场说失败，不必干等到超时；联想照旧不回。
    fn give_up(&self, request: &PredictionRequest) {
        if matches!(
            request.kind,
            PredictionKind::Translate | PredictionKind::CandidateTranslation
        ) {
            self.reply(request.sequence, Cached::default());
        }
    }

    fn reply(&self, sequence: u64, reply: Cached) {
        // 接收端没了说明 Predictor 已经被 drop，线程随后也会退出
        let _ = self.responses.send(Prediction {
            sequence,
            words: reply.words,
            sentence: reply.sentence,
        });
    }
}
