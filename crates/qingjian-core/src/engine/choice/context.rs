//! 没接选词模型时给单字调序：单个音节下前一页的单字，按「上一个词 → 这个字」的语言模型分、个人接续
//! 与最近几次纠正再比一次（`wo` 之后的 `ba` 出 把、`hao` 之后出 吧；刚连着挑几次的字先出）。
//! 接了选词模型（知意）时由它的重排负责（[`Engine::rerank_choices`]）。

use super::{CHINESE_RANK_LOG_PROB, UNKNOWN_LOG_PROB, last_word};
use crate::engine::keys::take_last_chars;
use crate::engine::{Engine, Learner};
use crate::{Candidate, CandidateKind};

/// 只看前这么多条候选里的单字（一页）。
const CONTEXT_WINDOW: usize = 9;

/// 上文最多取多少字来切出上一个词。
const CONTEXT_CHARS: usize = 12;

/// 上一个词后面接这个字的语言模型分 ln P 的权重。
const CONTEXT_LM_WEIGHT: f64 = 0.6;

/// 个人接续（上一个词后面接这个字的次数）按 ln(次数 + 1) 计入的权重。
const USER_PAIR_WEIGHT: f64 = 2.0;

/// 这个输入串下最近几次纠正里每出现一次加的分：排第二的字（位置先验差 3.4）连着挑三次排到第一。
const RECENT_PICK_WEIGHT: f64 = 1.5;

impl Engine {
    /// 查询的倒数几步：把前一页的单字按上文与最近纠正重排一次。位置先验里已经含了词频与长期选择次数，
    /// 上文要明显偏向另一个字、或最近连着纠正成另一个字才挪得动；前面不是汉字也没有最近纠正时不动。
    pub(in crate::engine) fn order_by_context(&self, items: &mut [Candidate]) {
        if self.choice.is_some() || self.english_mode {
            return;
        }
        let scope = self.composition.scope();
        let slots: Vec<usize> = items
            .iter()
            .enumerate()
            .take(CONTEXT_WINDOW)
            .filter(|(_, c)| {
                c.kind == CandidateKind::Chinese
                    && c.syllables.len() == 1
                    && c.text.chars().count() == 1
                    && self.learner.demotion(scope, &c.text) == 0
            })
            .map(|(index, _)| index)
            .collect();
        if slots.len() < 2 {
            return;
        }
        let model = self.language_model();
        let previous = if model.is_empty() {
            None
        } else {
            let context = match &self.rescoring_before {
                Some(before) => take_last_chars(before, CONTEXT_CHARS),
                None => self.history.recent(CONTEXT_CHARS).to_owned(),
            };
            last_word(&context, model)
        };
        let keys = self.choice_input_key(scope);
        let has_recent = if self.nine_key {
            slots.iter().any(|&index| {
                items[index]
                    .syllables
                    .first()
                    .is_some_and(|s| self.recent_picks.has(s))
            })
        } else {
            self.recent_picks.has(&keys)
        };
        if previous.is_none() && !has_recent {
            return;
        }
        let ngram = self.learner.user_ngram();
        let prev_unigram = previous
            .as_deref()
            .filter(|prev| prev.chars().count() == 1)
            .and_then(|prev| model.log_prob(None, prev));
        let mut scored: Vec<(f64, Candidate)> = slots
            .iter()
            .enumerate()
            .map(|(rank, &index)| {
                let candidate = &items[index];
                let context = previous.as_deref().map_or(0.0, |previous| {
                    let mut lm = model
                        .log_prob(Some(previous), &candidate.text)
                        .unwrap_or(UNKNOWN_LOG_PROB);
                    // 「好 + 吧」这类高频双字词在语料分词时合为一个词，拆开后的二元分 (好, 吧) 反而偏低；
                    // 用 P(prev+c) / P(prev) 补回被合词切分遮蔽的接续概率。
                    if let Some(prev_lp) = prev_unigram {
                        let mut joined =
                            String::with_capacity(previous.len() + candidate.text.len());
                        joined.push_str(previous);
                        joined.push_str(&candidate.text);
                        if let Some(joined_lp) = model.log_prob(None, &joined) {
                            lm = lm.max((joined_lp - prev_lp).min(0.0));
                        }
                    }
                    let pair = ngram.map_or(0, |n| n.pair(Some(previous), &candidate.text));
                    CONTEXT_LM_WEIGHT * lm + USER_PAIR_WEIGHT * f64::from(pair).ln_1p()
                });
                let recent_key = if self.nine_key {
                    candidate
                        .syllables
                        .first()
                        .map_or(keys.as_str(), String::as_str)
                } else {
                    keys.as_str()
                };
                let recent = self.recent_picks.count(recent_key, &candidate.text) as f64;
                let score = context + CHINESE_RANK_LOG_PROB[rank] + RECENT_PICK_WEIGHT * recent;
                (score, candidate.clone())
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (&index, (_, candidate)) in slots.iter().zip(scored) {
            items[index] = candidate;
        }
    }
}
