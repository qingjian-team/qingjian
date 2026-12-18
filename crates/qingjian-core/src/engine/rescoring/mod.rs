//! 神经重打分：整句转换的前几条路径交给字级模型（[`SentenceScorer`]）再排一次。
//!
//! 打分有两种接法：同步的（[`Engine::with_sentence_scorer`]，查询里当场打，CLI 评测用）和异步的
//! （[`Engine::with_async_sentence_scorer`]，后台线程；壳里用）。两种都经过一张「前文 + 文本 → 神经分」的缓存
//! （[`NeuralCache`]）：同步时缺的分当场补进去，异步时缺的先记下来，壳在用户停顿后调 [`Engine::request_rescoring`]
//! 一次送去后台，[`Engine::poll_rescoring`] 收到结果后再查一次，这时全部路径的分都在缓存里，排序自然换成重排后的。
//! 按键回调永远不等模型：先按词级模型出候选，模型的意见晚几十毫秒到。

use std::time::Duration;

use crate::Engine;
use crate::engine::keys::take_last_chars;
use crate::sentence::{Conversion, GenerationMode};

mod cache;
mod mode_scores;
mod wake;
mod worker;

#[cfg(test)]
mod tests;

pub(crate) use cache::NeuralCache;
pub use wake::Wake;
pub(crate) use wake::WakeSlot;
pub(crate) use worker::RescoreWorker;

/// 本地整句 / 选词模型停键后的防抖时长（全平台桌面壳共用唯一事实源）：
/// 要短到停键后很快换好首选，又要让连着敲（键间隔百来毫秒）时两轮在下一键前算完、不排队；
/// 后台线程排队时只算最新一条，敲得再快也不会越积越多。
pub const RESCORE_DEBOUNCE: Duration = Duration::from_millis(30);

/// 本地模型兜底轮询间隔：后台线程算完会通过 [`Wake`] 立即叫醒壳，轮询只在唤醒未触发时兜底。
pub const RESCORE_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// 本地模型单轮最长等待时长；后台线程异常卡住时兜底收手。
pub const RESCORE_MAX_WAIT: Duration = Duration::from_secs(2);

/// 缓存与后台线程共享的单次生成结果：`(前文, 按键, 输入模式, 带分候选列表)`。
pub(super) type GeneratedEntry = (String, String, GenerationMode, Vec<(String, f64)>);

/// 直接生成整句时的 beam 宽度：4 刚好对齐 Q8 `4×4` SIMD 微内核宽度（零第 5 束 `4×1` 尾巴），
/// 配合端侧字音约束与章句三元融合后，跨场景整句首选与 beam 5 持平或更高，p95 降 3.6–4.9 ms。
const GENERATE_BEAM: usize = 4;

/// 联合排序时给几条没进束的词图整句补算同口径 P2C 分；再往后的按束里最低分兜底。
pub(super) const FUSION_RESCORED: usize = 2;

/// 生成长度上限（字）。超过这个长度的输入用户早就分段上屏了，放开只会让最坏情况的延迟没有上界。
const GENERATE_MAX_CHARS: usize = 32;

/// 生成出来的整句最多取几条当候选（非融合单测入口用）。
#[cfg(test)]
const GENERATED_CANDIDATES: usize = 2;

impl Engine {
    /// 接了重打分器（同步或异步）。
    pub fn has_sentence_scorer(&self) -> bool {
        self.sentence_scorer.is_some()
            || self.rescorer.as_ref().is_some_and(RescoreWorker::is_alive)
    }

    /// 接了打分器、且它是拿来重排词图路径的（不是生成器）。
    pub(super) fn reranks_paths(&self) -> bool {
        self.has_sentence_scorer() && !self.generative
    }

    /// 接了生成器（含章·通变）：整句以它生成的为主。
    pub(in crate::engine) fn generates_sentences(&self) -> bool {
        self.has_sentence_scorer() && self.generative
    }

    /// 给模型看的前文：壳给了应用里的光标前文就用它（[`Self::set_rescoring_context`]），
    /// 否则用当前应用最近上屏的字符（太久没打的不算）；长度按 `neural_context` 截。
    pub(super) fn rescoring_context(&self) -> String {
        if self.neural_context == 0 {
            return String::new();
        }
        match &self.rescoring_before {
            Some(before) => take_last_chars(before, self.neural_context),
            None => self.history.recent(self.neural_context).to_owned(),
        }
    }

    /// 壳告知应用里光标前的文本（每次查询前给；应用给不出就 `None`，退回本会话历史）。
    pub fn set_rescoring_context(&mut self, before: Option<String>) {
        self.rescoring_before = before;
        self.invalidate_choice_snapshot();
    }

    /// 把几条整句路径按「路径分 + λ·(神经分 − 静态分)」重排。缓存里缺分的：同步打分器当场补，异步的先记下等壳来取；
    /// 有任何一条没分就不动顺序（半截重排比不重排还糟）。
    /// `keys` 是这批路径共同解释的那段用户按键（P2C 的条件）。
    /// 只改顺序，每条路径的 `score` 原样不动（理由见下面的注释）。
    pub(super) fn rescore_paths(&self, paths: &mut [Conversion], keys: &str) {
        if paths.len() < 2 || !self.reranks_paths() {
            return;
        }
        let context = self.rescoring_context();
        let mut cache = self.neural_cache.borrow_mut();
        cache.ensure_condition(&context, keys);
        let mut missing: Vec<String> = Vec::new();
        for path in paths.iter() {
            if cache.get(&path.text).is_none() && !missing.contains(&path.text) {
                missing.push(path.text.clone());
            }
        }
        if !missing.is_empty() {
            match &self.sentence_scorer {
                Some(scorer) => {
                    let texts: Vec<&str> = missing.iter().map(String::as_str).collect();
                    let scores = scorer.score(&context, keys, &texts);
                    if scores.len() != texts.len() {
                        return;
                    }
                    for (text, score) in texts.iter().zip(scores) {
                        cache.insert(text, score);
                    }
                }
                None => {
                    for text in &missing {
                        cache.want(text);
                    }
                    return;
                }
            }
        }
        // 神经分只决定名次，不写回 `score`：P2C 打的是 log P(汉字 | 拼音)，被拼音条件住，
        // 比静态分高十几二十 nat，抬升还随句子长短与静态模型的偏好变化。写回去会污染跨读法的比较
        // （拼写纠错的原样 vs 纠正、混输的头段 vs 整段），那两处的门槛都是按静态尺度定的：
        // `woxiangxuexirust` 就是这么被「纠正」成 我想学习如斯 的。
        let lambda = self.neural_weight;
        let rescored = |path: &Conversion| {
            let neural = cache.get(&path.text).expect("filled above");
            path.score + lambda * (neural - path.static_score)
        };
        paths.sort_by(|a, b| {
            rescored(b)
                .partial_cmp(&rescored(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.last_rescored.set(true);
    }

    /// 不经词图，让模型直接按整段按键生成整句，最好的在前。
    ///
    /// 词图只会把按键读成拼音，中英混输（`yongdockerbushuhenfangbian`）与生词在它那里没有路径，
    /// 出来的只能是把英文段硬读成拼音的结果（用的哦乘客仍不熟很方便）。这条路不受读法限制。
    /// 同步打分器当场生成，异步的先记下、等壳在用户停顿后取（与重打分同一次请求）。
    #[cfg(test)]
    pub(super) fn generated_sentences(&self, keys: &str) -> Vec<String> {
        self.generated_sentences_scored_with_mode(keys, GenerationMode::Full)
            .into_iter()
            .take(GENERATED_CANDIDATES)
            .map(|(text, _)| text)
            .collect()
    }

    /// 返回最多 `GENERATE_BEAM` 条带 P2C log 概率分的生成整句（供联合重排使用）。
    pub(super) fn generated_sentences_scored_with_mode(
        &self,
        keys: &str,
        mode: GenerationMode,
    ) -> Vec<(String, f64)> {
        if keys.is_empty() || !self.has_sentence_scorer() {
            return Vec::new();
        }
        let mut cache = self.neural_cache.borrow_mut();
        let context = self.rescoring_context();
        if let Some(items) = cache.generated(&context, keys, mode) {
            return items.to_vec();
        }
        let Some(scorer) = &self.sentence_scorer else {
            cache.want_generation(&context, keys, mode);
            return Vec::new();
        };
        let items = scorer.generate_scored(&context, keys, mode, GENERATE_BEAM, GENERATE_MAX_CHARS);
        cache.insert_generated(&context, keys, mode, items.clone());
        items
    }

    /// 按与生成完全一致的 `(context, keys, mode)` 口径补算若干候选的 P2C log 概率。
    /// 同步打分器当场补；异步的先记下，随下一次 [`Self::request_rescoring`] 送去后台，这一轮缺分的返回 `None`。
    pub(super) fn score_p2c_candidates(
        &self,
        keys: &str,
        mode: GenerationMode,
        texts: &[&str],
    ) -> Vec<Option<f64>> {
        if texts.is_empty() || !self.has_sentence_scorer() {
            return vec![None; texts.len()];
        }
        let context = self.rescoring_context();
        let mut cache = self.neural_cache.borrow_mut();
        let scores = cache.mode_scores_mut();
        scores.ensure_condition(&context, keys, mode);
        let mut missing: Vec<&str> = Vec::new();
        for &text in texts {
            if scores.get(text).is_none() && !missing.contains(&text) {
                missing.push(text);
            }
        }
        if !missing.is_empty() {
            match &self.sentence_scorer {
                Some(scorer) => {
                    let computed = scorer.score_with_mode(&context, keys, mode, &missing);
                    if computed.len() == missing.len() {
                        for (&text, score) in missing.iter().zip(computed) {
                            scores.insert(text, score);
                        }
                    }
                }
                None => missing.iter().for_each(|text| scores.want(text)),
            }
        }
        texts.iter().map(|t| scores.get(t)).collect()
    }

    /// 异步打分器还在等这段按键的生成结果时，把可能进联合排序的词图整句一并记下补分，
    /// 生成结果回来的那次查询就有同口径的分可比，不必再等一轮。
    pub(super) fn prefetch_p2c_scores(&self, keys: &str, mode: GenerationMode, texts: &[&str]) {
        if self.sentence_scorer.is_some() || texts.is_empty() {
            return;
        }
        let context = self.rescoring_context();
        let mut cache = self.neural_cache.borrow_mut();
        let scores = cache.mode_scores_mut();
        scores.ensure_condition(&context, keys, mode);
        // 束里最多 `GENERATE_BEAM` 条与词图重合，再往后 `FUSION_RESCORED` 条就盖住联合排序要补分的那几条
        for text in texts.iter().take(GENERATE_BEAM + FUSION_RESCORED) {
            scores.want(text);
        }
    }

    /// 最近一次查询里有整句路径还没拿到神经分、或有整段还没生成：壳该在用户停顿后调 [`Self::request_rescoring`]。
    pub fn rescoring_pending(&self) -> bool {
        self.choice_pending()
            || self.rescorer.is_some() && {
                let cache = self.neural_cache.borrow();
                cache.has_wanted()
                    || cache.wanted_generation().is_some()
                    || cache.mode_scores().has_wanted()
            }
    }

    /// 把攒着的文本送去后台打分。没接异步打分器或没什么要打的返回 `false`。
    pub fn request_rescoring(&mut self) -> bool {
        let chose = self.request_choice();
        let Some(worker) = &self.rescorer else {
            return chose;
        };
        let mut cache = self.neural_cache.borrow_mut();
        let wanted = cache.take_wanted();
        let generate = cache.take_wanted_generation();
        let mode_texts = cache.mode_scores_mut().take_wanted();
        if wanted.is_empty() && generate.is_none() && mode_texts.is_none() {
            return chose;
        }
        tracing::debug!(
            texts = wanted.len(),
            generate = generate.is_some(),
            mode_texts = mode_texts
                .as_ref()
                .map_or(0, |(_, _, _, texts)| texts.len()),
            "neural request"
        );
        worker.submit(
            cache.context().to_owned(),
            cache.keys().to_owned(),
            wanted,
            generate,
            mode_texts,
        );
        true
    }

    /// 收后台打好的分。最近一次请求的结果到了返回 `true`，壳该重新 [`Self::query`] 一次、停止轮询；前文已经变了的分丢掉。
    ///
    /// 更早的请求的结果也照样收进缓存，但不返回 `true`：打字比模型快时上一次的结果会先到，
    /// 壳要是把它当成这一轮的、停了轮询，晚几十毫秒到的这次整句就没人取了（macOS 上 `firefoxliulanqi` 上屏成「覅」）。
    pub fn poll_rescoring(&mut self) -> bool {
        let mut updated = self.poll_choice();
        let Some(worker) = &self.rescorer else {
            return updated;
        };
        let latest = worker.latest();
        while let Some(scored) = worker.poll() {
            updated |= scored.serial == latest;
            let mut cache = self.neural_cache.borrow_mut();
            if let Some((context, keys, mode, texts)) = scored.generated
                && context == self.rescoring_context()
            {
                cache.insert_generated(&context, &keys, mode, texts);
            }
            if let Some((request, scores)) = &scored.mode_scored {
                cache.mode_scores_mut().insert_scored(request, scores);
            }
            if scored.context != cache.context()
                || scored.keys != cache.keys()
                || scored.scores.len() != scored.texts.len()
            {
                continue;
            }
            for (text, score) in scored.texts.iter().zip(scored.scores) {
                cache.insert(text, score);
            }
        }
        updated
    }
}
