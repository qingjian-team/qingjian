//! 选词模型重排（试验）：候选窗前几条里盖住整段输入的，交给选词模型（知意）比一次，挑中的挪到它们的第一位。
//!
//! 规则照知意输入法引擎的 laya 重排：只看前 18 条，可比的至少两条才比；分是模型 log softmax、二元 LM 的 ln P
//! 与位置先验之和。和整句重打分走同一套停顿后请求的流程（[`Engine::request_rescoring`] / [`Engine::poll_rescoring`]）：
//! 查询时没分就记下这页，壳停顿后送去后台，分回来再查一次就排好了。

mod char_table;
mod compose;
mod context;
mod finished;
mod job;
mod model;
mod profile;
mod ranker;
mod recent;
mod request;
mod score;
mod tier;
mod worker;

use std::sync::Arc;

use super::input_log::ChoiceNote;
use super::{Engine, Learner};
use crate::sentence::{LanguageModel, segment_text};
use crate::{Candidate, CandidateKind, Correction};

use crate::engine::keys::take_last_chars;
pub use char_table::CharTable;
pub(crate) use compose::ComposeRequest;
use finished::Finished;
use job::Job;
pub use model::ChoiceModel;
pub use profile::ChoiceProfile;
pub(crate) use ranker::{ChoiceRanker, PreRerankSnapshot, SnapshotGuard};
pub(in crate::engine) use recent::RecentPicks;
pub(crate) use request::ChoiceRequest;
pub use score::ChoiceScore;
pub use tier::ChoiceTier;

/// 最多看前这么多条候选（知意 `laya` 的 2 × 每页 9 条），各档在这以内取。
const WINDOW: usize = 18;

/// 选词模型重排里，用户选过的词库词至少这么多字才无条件压过模型（[`Engine::chosen_long_word`]）；
/// 两字词库词在有上下文时仍交给选词模型裁决（`shiyong` 选过 使用，这次要 是用）。
/// 本地整句插入（`Engine::chosen_word_beats_sentence`）也以此为单次即可优先的长词门槛。
pub(in crate::engine) const CHOSEN_WORD_MIN_CHARS: usize = 3;

/// 至少这么多条可比的才重排。
const MIN_CANDIDATES: usize = 2;

/// 中文候选里要的词在第几位的 ln P：冻结日志（2026-09-12）1.26 万次词与整句上屏选中位置的分布，加一平滑。
/// 我们的顺序里带着个人学习，模型看不到，靠它把原来的名次带进来。
const CHINESE_RANK_LOG_PROB: [f64; WINDOW] = [
    -0.071, -3.443, -4.197, -4.944, -5.683, -6.077, -6.554, -6.611, -6.736, -6.736, -7.652, -7.498,
    -7.365, -7.835, -8.346, -7.835, -8.346, -8.346,
];

/// 英文候选同上：冻结日志 269 次英文上屏。
const ENGLISH_RANK_LOG_PROB: [f64; 5] = [-0.171, -3.02, -3.02, -4.561, -5.659];

/// 语言模型不认识的字（同文本切词）。
const UNKNOWN_LOG_PROB: f64 = -18.5;

/// 首位为未学过词库词时，至少有这么多汉字前文才放宽静态词频位置先验与二元 LM 权重，
/// 避免把单字/空前文噪音误当真实语境。
const UNLEARNED_CONTEXT_MIN_HAN: usize = 2;

/// 未学过词库词且有真实中文前文时，敲出读音那一组的语言模型与位置先验缩放（其他读法不缩，见 `rerank_choices`）：
/// 完整位置先验（-3.37 nat）本为保护个人学习设，静态词频下会压死知意按长程语境判出的同音词；
/// 保留 0.25 位置先验（-0.84 nat）作防噪平局保护、0.7 语言模型分兼顾局部搭配，已学词仍保持完整先验。
const UNLEARNED_CONTEXT_LM_SCALE: f64 = 0.7;
const UNLEARNED_CONTEXT_PRIOR_SCALE: f64 = 0.25;

impl Engine {
    /// 接上或卸掉选词模型（后台线程随之起停）。
    pub fn set_choice_model(&mut self, model: Option<Arc<dyn ChoiceModel>>) {
        let wake = self.wake.clone();
        self.choice = model.map(|model| ChoiceRanker::new(model, wake));
    }

    /// 接上或卸掉短语级语言模型：选词重排里整段候选的语言模型分改由它给（按 `PHRASE_WEIGHT` 加权）。
    pub fn set_phrase_model(&mut self, model: Option<Arc<dyn crate::sentence::PhraseModel>>) {
        self.phrase_model = model;
        self.invalidate_choice_snapshot();
    }

    /// 换档，下一次查询就按新档比。
    pub fn set_choice_tier(&mut self, tier: ChoiceTier) {
        self.choice_tier = tier;
        self.invalidate_choice_snapshot();
    }

    /// 清除 Round-2 重排前 `Query` 快照（任何可能改变词图或候选列表的写操作调用）。
    pub(in crate::engine) fn invalidate_choice_snapshot(&self) {
        if let Some(choice) = &self.choice {
            choice.clear_snapshot();
        }
    }

    fn choice_snapshot_guard(&self) -> Option<SnapshotGuard> {
        let choice = self.choice.as_ref()?;
        let profile = choice.model.profile();
        let limit = self
            .choice_tier
            .context_chars_capped(self.english_mode, profile.max_context_chars);
        let context = match &self.rescoring_before {
            Some(before) => take_last_chars(before, limit),
            None => self.history.recent(limit).to_owned(),
        };
        Some(SnapshotGuard {
            typed: self.composition.typed_text(),
            cursor: self.composition.cursor(),
            single_chars: self.composition.single_chars(),
            english_mode: self.english_mode,
            held: self.held_text(),
            aux_active: self.aux_segment().is_some(),
            choice_tier: self.choice_tier,
            context,
            blocked_len: self.blocked.len(),
            custom_phrases_len: self.custom_phrases.len(),
        })
    }

    /// Round 2 命中：如果后台选词打分已到且期间状态未变，直接取回 Round 1 重排前快照，跳过整套词图重算。
    pub(super) fn take_choice_snapshot(&self) -> Option<(crate::Query, Vec<String>)> {
        let guard = self.choice_snapshot_guard()?;
        self.choice.as_ref()?.take_ready_snapshot(&guard)
    }

    /// Round 1 未命中打分缓存且无待出字请求时，留存一份重排前 `Query` 供 Round 2 复用。
    pub(super) fn save_choice_snapshot(&self, request: ChoiceRequest, query: &crate::Query) {
        let Some(choice) = &self.choice else {
            return;
        };
        if !choice.compose_wanted.borrow().is_empty() {
            return;
        }
        let Some(guard) = self.choice_snapshot_guard() else {
            return;
        };
        choice.save_snapshot(PreRerankSnapshot {
            guard,
            request,
            query: query.clone(),
            corrected_alternates: self.corrected_alternates.borrow().clone(),
        });
    }

    /// 最近一次查询里选词模型给这页各候选的分（没排过为空）：评测归因用。
    pub fn last_choice_scores(&self) -> Vec<ChoiceScore> {
        self.last_choice_scores.borrow().clone()
    }

    pub fn has_choice_model(&self) -> bool {
        self.choice.is_some()
    }

    /// 查询的最后一步：这页有分就按模型重排，没分记下等壳来取（返回刚记下的待打分请求，供上层按需留存快照）。
    /// `correction` 是这次查询生效的整段纠错：候选按纠正后的拼音查出来，对齐也要用纠正后的拼音。
    pub(super) fn rerank_choices(
        &self,
        items: &mut Vec<Candidate>,
        correction: Option<&Correction>,
    ) -> Option<ChoiceRequest> {
        let choice = self.choice.as_ref()?;
        let english = self.english_mode;
        let scope = self.composition.scope();
        let keys = match correction {
            Some(correction) if !english => correction.segmentation.joined(""),
            _ => self.choice_alignment_keys(scope, items, english, &*choice.model)?,
        };
        // 英文模式只比英文补全，和敲的一样的那个词留在原位；中文模式只比中文，夹在里面的英文词、emoji 不动。
        // 敲错边读出的备选不比：知意把 `suran` 的 虽然 当成 `su` 是 `sui` 的简拼对齐上，重排里的语言模型分与位置先验
        // 只看词常不常用，会把它顶到用户敲对的 肃然 前面（上屏 → 商品、这俩 → 这里 都是这么丢的）。
        // 用户在这串键下手动降权的候选也不参与重排，避免选词模型把刚降权的词又拉回首位。
        //
        // 整句在重排前最多放了 `CHOICE_SENTENCE_CANDIDATES`（16）条供模型挑，会在重排后按长度截断。
        // 为避免 16 条整句在 Balanced（window=9）/ Saver（window=5）下把紧跟其后的全覆盖词库词
        // （如 `buxuya` 的「不需要」、`yaobuya` 的「要不要」）挤出重排窗口，这里先预留紧随整句块后的可对齐词级候选。
        let window = self.choice_tier.window();
        let corrected = self.corrected_alternates.borrow();
        let direct_aux = self.direct_aux_consumptions.borrow();
        let direct_aux_active = direct_aux.scope == scope && !direct_aux.consumptions.is_empty();
        let align_candidate = |candidate: &Candidate| -> Option<Vec<u32>> {
            if corrected.contains(&candidate.text)
                || self.learner.demotion(scope, &candidate.text) > 0
            {
                return None;
            }
            if direct_aux_active {
                let recorded = direct_aux.consumptions.iter().find(|(t, k, s, _)| {
                    t == &candidate.text && *k == candidate.kind && s == &candidate.syllables
                });
                if direct_aux.strict_choice_filter {
                    // 直接辅码主路径下只比吃满整段作用域的辅码命中候选，避免 3 键单字后的 2 键普通单字反超辅码命中
                    if !recorded.is_some_and(|(_, _, _, consumed)| *consumed == scope.len()) {
                        return None;
                    }
                } else if recorded.is_some() {
                    // 标准双拼里顺带插入的第 2 位直接辅码备选词不参与音码重排
                    return None;
                }
            }
            match candidate.kind {
                CandidateKind::English
                    if english && !candidate.text.eq_ignore_ascii_case(&keys) =>
                {
                    Some(choice.model.letter_units(&keys))
                }
                CandidateKind::Chinese | CandidateKind::Sentence if !english => {
                    choice.model.align(&keys, &candidate.syllables)
                }
                _ => None,
            }
        };
        let mut whole: Vec<(usize, Vec<u32>)> = Vec::new();
        if english {
            for (index, candidate) in items.iter().enumerate().take(window) {
                if let Some(units) = align_candidate(candidate) {
                    whole.push((index, units));
                }
            }
        } else {
            let mut extra_chinese: Vec<(usize, Vec<u32>)> = Vec::new();
            let trailing_words_start = items
                .iter()
                .position(|c| c.kind == CandidateKind::Sentence)
                .and_then(|first_sent| {
                    items[first_sent..]
                        .iter()
                        .position(|c| c.kind != CandidateKind::Sentence)
                        .map(|offset| first_sent + offset)
                });
            let lead_syllables = items
                .iter()
                .find(|c| matches!(c.kind, CandidateKind::Chinese | CandidateKind::Sentence))
                .map_or(0, |c| c.syllables.len());
            if let Some(start) = trailing_words_start
                && start >= window
            {
                for (offset, candidate) in items[start..].iter().take(window).enumerate() {
                    if candidate.kind == CandidateKind::Chinese
                        && candidate.syllables.len() == lead_syllables
                        && let Some(units) = align_candidate(candidate)
                    {
                        extra_chinese.push((start + offset, units));
                        if extra_chinese.len() >= 3.min(window.saturating_sub(1)) {
                            break;
                        }
                    }
                }
            }
            let lead_budget = window.saturating_sub(extra_chinese.len());
            for (index, candidate) in items.iter().enumerate().take(lead_budget) {
                if let Some(units) = align_candidate(candidate) {
                    whole.push((index, units));
                }
            }
            whole.extend(extra_chinese);
        }
        if whole.len() < MIN_CANDIDATES {
            return None;
        }
        let profile = choice.model.profile();
        let limit = self
            .choice_tier
            .context_chars_capped(english, profile.max_context_chars);
        let context = match &self.rescoring_before {
            Some(before) => take_last_chars(before, limit),
            None => self.history.recent(limit).to_owned(),
        };
        let request = ChoiceRequest {
            context,
            from_app: self.rescoring_before.is_some(),
            typed: whole[0].1.clone(),
            texts: whole.iter().map(|(i, _)| items[*i].text.clone()).collect(),
        };
        let Some((logits, ms)) = choice.cached(&request) else {
            *choice.wanted.borrow_mut() = Some(request.clone());
            return Some(request);
        };
        if logits.len() != whole.len() {
            return None;
        }
        let log_probs = log_softmax(&logits);
        let lead = &items[whole[0].0];
        let aligned = |k: usize| whole[k].1 == request.typed;
        let has_peers = (1..whole.len()).any(aligned);
        let multi_sentence_pool = lead.syllables.len() >= crate::engine::ALTERNATE_MIN_SYLLABLES;
        // 1–2 音节后台只有单条整句，沿用「仅当另一读法词库词拿到过半概率时按词尺度比较」的规则，
        // 避免把 2 字组句（`zaifa → 在发`、`zhizai → 只在`）的负语言模型分翻倍压给同音词库词；
        // 3 音节及以上后台有 16 条整句池，同池混有词库词（`Chinese`）与整句（`Sentence`）时统一用 1.0 公平比较。
        let compare_as_words = !multi_sentence_pool
            && lead.kind == CandidateKind::Sentence
            && !has_peers
            && whole
                .iter()
                .zip(&log_probs)
                .any(|((index, units), probability)| {
                    *units != request.typed
                        && units.len() == request.typed.len()
                        && items[*index].kind == CandidateKind::Chinese
                        && *probability > -std::f64::consts::LN_2
                });
        let all_sentences = !english
            && whole
                .iter()
                .all(|(index, _)| items[*index].kind == CandidateKind::Sentence);
        let model = self.language_model();
        let phrase = (!english)
            .then_some(self.phrase_model.as_ref())
            .flatten()
            .map(|phrase| {
                let texts: Vec<&str> = request.texts.iter().map(String::as_str).collect();
                phrase.score(&request.context, &texts)
            })
            .filter(|scores| scores.len() == request.texts.len());
        let previous = (!english)
            .then(|| last_word(&request.context, model))
            .flatten();
        // 计算未截断前的后台整句池对后面词级候选名次的虚增偏移：
        // 前台只会展示该长度上限条数的整句，紧随其后的词级候选先验应按真实展示位置算，而不是按 16 条池尾算。
        let sent_display_cap = if english {
            WINDOW
        } else {
            let syls = items[whole[0].0].syllables.len();
            crate::engine::query::sentence_display_limit(syls)
        };
        let sentence_count_before = |target_index: usize| {
            items[..target_index]
                .iter()
                .filter(|c| c.kind == CandidateKind::Sentence)
                .count()
        };
        let lead_learned = !english
            && (self.learner.choice_weight(&keys, &lead.text) > 0
                || self.learner.weight(&lead.text) > 0);
        // 首位是未学过的词库词且有真实中文前文时，首位顺序只反映静态词频而非个人习惯，放宽先验权重让模型按语境裁决；
        // 已学词仍保持完整位置先验保护个人选择习惯。
        let unlearned_word_with_context = !english
            && lead.kind == CandidateKind::Chinese
            && !lead_learned
            && request
                .context
                .chars()
                .filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c))
                .count()
                >= UNLEARNED_CONTEXT_MIN_HAN;
        let scores: Vec<ChoiceScore> = (0..whole.len())
            .map(|k| {
                let rank = whole[k].0;
                let (language_model, prior) = if english {
                    (
                        0.0,
                        profile.english_rank_weight * ENGLISH_RANK_LOG_PROB[rank.min(4)],
                    )
                } else {
                    let lm = match &phrase {
                        Some(scores) => profile.phrase_weight * scores[k],
                        None => {
                            profile.lm_weight
                                * text_log_prob(previous.as_deref(), &request.texts[k], model)
                        }
                    };
                    let scale = if multi_sentence_pool {
                        if all_sentences {
                            profile.sentence_terms_scale
                        } else {
                            1.0
                        }
                    } else if lead.kind == CandidateKind::Sentence
                        && items[rank].kind == CandidateKind::Sentence
                        && !(k == 0 && compare_as_words)
                    {
                        profile.sentence_terms_scale
                    } else {
                        1.0
                    };
                    let prior_rank = if items[rank].kind == CandidateKind::Chinese {
                        let excess = sentence_count_before(rank).saturating_sub(sent_display_cap);
                        rank.saturating_sub(excess)
                    } else {
                        rank
                    };
                    // 只放宽敲出读音的这一组：组内先后只是静态词频，先验缩到 0.25、语言模型分缩到 0.7 让模型按语境挑；
                    // 其他读法与补全（`jiasha` 读成 加上、`taowa` 读成 逃亡）保持满额语言模型分与完整先验，
                    // 两边尺度不同是有意的：放宽后仍要护住用户敲的读音，不让模型借语境把猜测词顶上来
                    if unlearned_word_with_context && aligned(k) {
                        (
                            UNLEARNED_CONTEXT_LM_SCALE * lm,
                            UNLEARNED_CONTEXT_PRIOR_SCALE
                                * profile.rank_weight
                                * CHINESE_RANK_LOG_PROB[prior_rank.min(WINDOW - 1)],
                        )
                    } else {
                        (
                            scale * lm,
                            scale
                                * profile.rank_weight
                                * CHINESE_RANK_LOG_PROB[prior_rank.min(WINDOW - 1)],
                        )
                    }
                };
                ChoiceScore {
                    text: request.texts[k].clone(),
                    rank,
                    model: profile.model_scale * log_probs[k],
                    language_model,
                    prior,
                }
            })
            .collect();
        let total = |s: &ChoiceScore| s.model + s.language_model + s.prior;
        let compare = |&a: &usize, &b: &usize| total(&scores[a]).total_cmp(&total(&scores[b]));
        let mut best = (0..scores.len()).max_by(compare).unwrap_or(0);
        // 只保护已经敲全、有多个同音候选的词库读法。组内仍按原分挑词，跨读法才合并
        // 同音词分摊的选词概率。补全词需要同时赢过该读法的模型概率和融合分。
        if !aligned(best)
            && has_peers
            && lead.kind == CandidateKind::Chinese
            && lead.syllables.concat() == keys
        {
            let group = || (0..scores.len()).filter(|&k| aligned(k));
            let preferred = group().max_by(compare).unwrap_or(0);
            let mass = group().map(|k| log_probs[k].exp()).sum::<f64>().ln();
            let score = &scores[preferred];
            let combined = profile.model_scale * mass + score.language_model + score.prior;
            if log_probs[best] <= mass || total(&scores[best]) <= combined {
                best = preferred;
            }
        }
        if let Some(chosen) = self.chosen_long_word(items, &whole, &keys, correction, best) {
            best = chosen;
        }
        // 在保持词级候选相对顺序不变的前提下，把重排窗口内其余整句也按融合总分降序排列，
        // 避免后续 `trim_sentence_alternates` 按长度截断时把模型真次优整句裁掉而留下更差的静态词图路径。
        let mut sentence_order: Vec<usize> = (0..whole.len())
            .filter(|&k| k != best && items[whole[k].0].kind == CandidateKind::Sentence)
            .collect();
        sentence_order.sort_by(|&a, &b| {
            total(&scores[b])
                .total_cmp(&total(&scores[a]))
                .then_with(|| a.cmp(&b))
        });
        *self.last_choice_scores.borrow_mut() = scores;
        self.last_rescored.set(true);
        self.last_choice.set(Some(ChoiceNote {
            from: whole[best].0 - whole[0].0,
            ctx: request.context.chars().count(),
            app: request.from_app,
            ms,
        }));
        let best_pos = whole[best].0;
        if best != 0 {
            let candidate = items.remove(best_pos);
            items.insert(whole[0].0, candidate);
        }
        if sentence_order.len() >= 2 {
            let shifted = |k: usize| {
                let pos = whole[k].0;
                if best != 0 && pos < best_pos {
                    pos + 1
                } else {
                    pos
                }
            };
            let mut slots: Vec<usize> = sentence_order.iter().map(|&k| shifted(k)).collect();
            slots.sort_unstable();
            let reordered: Vec<Candidate> = sentence_order
                .iter()
                .map(|&k| items[shifted(k)].clone())
                .collect();
            for (slot, cand) in slots.into_iter().zip(reordered) {
                items[slot] = cand;
            }
        }
        None
    }

    /// 给选词模型对齐（`ChoiceModel::align`）与长期选词保护用的全拼键串：
    /// - 英文模式或全拼直接去掉 `'`；
    /// - 双拼直接辅码命中整段时，用首条全覆盖候选的音节串；
    /// - 双拼 / 注音用整段解干净后的全拼串（混输多读法时取能与主候选对齐的那条）；
    /// - 解不完（含未解尾巴或英文尾段）返回 `None`，不拿半截读法错比。
    fn choice_alignment_keys(
        &self,
        scope: &str,
        items: &[Candidate],
        english: bool,
        model: &dyn ChoiceModel,
    ) -> Option<String> {
        let literal = || scope.chars().filter(|c| *c != '\'').collect();
        if english || (self.shuangpin.is_none() && !self.zhuyin) {
            return Some(literal());
        }
        if self.direct_aux_active() {
            let snapshot = self.direct_aux_consumptions.borrow();
            if snapshot.strict_choice_filter
                && snapshot.scope == scope
                && !snapshot.consumptions.is_empty()
            {
                return items.iter().find_map(|candidate| {
                    if !matches!(
                        candidate.kind,
                        CandidateKind::Chinese | CandidateKind::Sentence
                    ) || candidate.syllables.is_empty()
                    {
                        return None;
                    }
                    let covers_all = snapshot.consumptions.iter().any(|(t, k, s, consumed)| {
                        *consumed == scope.len()
                            && t == &candidate.text
                            && *k == candidate.kind
                            && s == &candidate.syllables
                    });
                    covers_all.then(|| candidate.syllables.concat())
                });
            }
        }
        let complete: Vec<String> = self
            .decode_readings(scope)
            .into_iter()
            .filter(|decoded| decoded.tail().is_empty() && !decoded.pinyin().is_empty())
            .map(|decoded| {
                decoded
                    .pinyin()
                    .chars()
                    .filter(|c| *c != '\'')
                    .collect::<String>()
            })
            .collect();
        match complete.as_slice() {
            [] => None,
            [only] => Some(only.clone()),
            many => {
                // 混输多读法：优先用能对齐到首个中文/整句候选的那条全拼读法
                let lead = items.iter().find(|c| {
                    matches!(c.kind, CandidateKind::Chinese | CandidateKind::Sentence)
                        && !c.syllables.is_empty()
                });
                if let Some(lead) = lead
                    && let Some(matched) = many
                        .iter()
                        .find(|pinyin| model.align(pinyin, &lead.syllables).is_some())
                {
                    return Some(matched.clone());
                }
                Some(many[0].clone())
            }
        }
    }

    /// 用户在这串键下选得比模型挑的 `best` 多的三字及以上词或整句、或用户自造词（在 `whole` 里的序号）：
    /// 模型看不到个人学习，语言模型又不认识 左上角、多孩家庭、未侵权 或自造短词（清简、奶龙），按分数它们每次都输给
    /// 模型偏爱的候选。普通两字词库词不这样，同一串键这次要词还是要整句由上下文定（`shiyong` 选过 使用，这次要 是用）。
    fn chosen_long_word(
        &self,
        items: &[Candidate],
        whole: &[(usize, Vec<u32>)],
        keys: &str,
        correction: Option<&Correction>,
        best: usize,
    ) -> Option<usize> {
        // 全拼打错时选择记在敲的原串名下，打对时记在正确的拼音名下，两边都算
        let weight = |k: usize| {
            let text = &items[whole[k].0].text;
            let typed = correction.map_or(0, |c| self.learner.choice_weight(&c.original, text));
            typed.max(self.learner.choice_weight(keys, text))
        };
        (0..whole.len())
            .filter(|&k| {
                let candidate = &items[whole[k].0];
                match candidate.kind {
                    CandidateKind::Chinese => {
                        candidate.text.chars().count() >= CHOSEN_WORD_MIN_CHARS
                            || (self.is_user_word(candidate)
                                && !self.learner.is_auto_user_word(&candidate.text))
                    }
                    CandidateKind::Sentence => {
                        candidate.text.chars().count() >= CHOSEN_WORD_MIN_CHARS
                    }
                    _ => false,
                }
            })
            .max_by_key(|&k| weight(k))
            .filter(|&k| weight(k) > weight(best))
    }

    /// 这段音节的字分布（选词模型按音节出的），整句词图给路径上的字打分用。算好了就给；没算过就记下来，
    /// 等壳停顿后和选词打分一起送去后台（[`Self::request_choice`]），这次先不用。
    pub(in crate::engine) fn char_table(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
    ) -> Option<Arc<CharTable>> {
        let choice = self.choice.as_ref()?;
        let profile = choice.model.profile();
        let limit = self
            .choice_tier
            .context_chars_capped(false, profile.max_context_chars);
        let context = match &self.rescoring_before {
            Some(before) => take_last_chars(before, limit),
            None => self.history.recent(limit).to_owned(),
        };
        let key = compose_key(&context, patterns);
        if let Some(table) = choice.table(&key) {
            return table;
        }
        let mut wanted = choice.compose_wanted.borrow_mut();
        if !wanted.iter().any(|request| request.key == key) {
            wanted.push(ComposeRequest {
                key,
                context,
                syllables: patterns
                    .iter()
                    .map(|p| (p.text.to_owned(), p.complete))
                    .collect(),
            });
        }
        None
    }

    /// 查询开头：上一次查询记下、还没送出的出字请求作废，只留这次要的。逐键打字时每个前缀都会记一条，
    /// 不清的话停键后几十个过时前缀排队先算，整句那张表要等好几百毫秒（空格早就上屏了）。
    pub(super) fn forget_stale_compose(&self) {
        if let Some(choice) = &self.choice {
            choice.compose_wanted.borrow_mut().clear();
        }
    }

    /// 有一页等着选词模型打分，或有输入等着出字。
    pub(super) fn choice_pending(&self) -> bool {
        self.choice.as_ref().is_some_and(|choice| {
            choice.wanted.borrow().is_some() || !choice.compose_wanted.borrow().is_empty()
        })
    }

    /// 把等着出字的输入、或等着的那页送去后台；都没有返回 `false`。有字要出时只送出字：它回来后词图会变、
    /// 这一页也跟着变，先给旧页打分是白算，还让出字晚几十毫秒；壳重查后新的一页再来一轮。
    pub(super) fn request_choice(&self) -> bool {
        let Some(choice) = &self.choice else {
            return false;
        };
        let compose: Vec<ComposeRequest> = choice.compose_wanted.borrow_mut().drain(..).collect();
        if !compose.is_empty() {
            choice.wanted.borrow_mut().take();
            choice.worker.submit(Job::Compose(compose));
            return true;
        }
        let Some(request) = choice.wanted.borrow_mut().take() else {
            return false;
        };
        choice.worker.submit(Job::Score(request));
        true
    }

    /// 收后台打好的分与字分布；最近一次请求的到了返回 `true`。
    pub(super) fn poll_choice(&self) -> bool {
        let Some(choice) = &self.choice else {
            return false;
        };
        let latest = choice.worker.latest();
        let mut updated = false;
        while let Some((serial, finished)) = choice.worker.poll() {
            match finished {
                Finished::Scored {
                    request,
                    logits,
                    ms,
                } => {
                    if logits.len() != request.texts.len() {
                        continue;
                    }
                    *choice.scored.borrow_mut() = Some((request, logits, ms));
                }
                Finished::Composed(tables) => {
                    choice.clear_snapshot();
                    for (key, table) in tables {
                        choice.insert_table(key, table);
                    }
                }
            }
            updated |= serial == latest;
        }
        updated
    }
}

/// 词 `text`（从第 `start` 个音节起，读音 `syllables`）在字分布里的得分，乘这张表的 [`CharTable::weight`]：
/// 读音与敲的一致的字按「比这个位置最好的字差多少」算（下限 [`EMISSION_FLOOR`]）；敲错边、模糊音改过读音的字
/// 字分布是按敲的音节出的、说明不了它，固定扣 [`ALTERED_EMISSION`]，取舍交给原来的纠错代价。
pub(in crate::engine) fn char_emission(
    table: &CharTable,
    patterns: &[qingjian_dictionary::SyllablePattern<'_>],
    start: usize,
    text: &str,
    syllables: &[String],
) -> f64 {
    let floor = table.floor();
    let altered = table.altered();
    text.chars()
        .enumerate()
        .map(|(offset, ch)| {
            let slot = start + offset;
            let as_typed = match (patterns.get(slot), syllables.get(offset)) {
                (Some(typed), Some(reading)) => {
                    if typed.complete {
                        reading == typed.text
                    } else {
                        reading.starts_with(typed.text)
                    }
                }
                _ => false,
            };
            if !as_typed {
                return altered;
            }
            table.relative(slot, ch).map_or(floor, f64::from).max(floor)
        })
        .sum::<f64>()
        * table.weight()
}

/// 字分布的缓存键：前文与音节串（敲全的音节后跟 `|`，没敲全的跟 `~`）。
fn compose_key(context: &str, patterns: &[qingjian_dictionary::SyllablePattern<'_>]) -> String {
    let mut key = String::with_capacity(context.len() + 8 * patterns.len());
    key.push_str(context);
    key.push('\x01');
    for pattern in patterns {
        key.push_str(pattern.text);
        key.push(if pattern.complete { '|' } else { '~' });
    }
    key
}

fn log_softmax(logits: &[f32]) -> Vec<f64> {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max) as f64;
    let sum: f64 = logits.iter().map(|&l| (l as f64 - max).exp()).sum();
    logits.iter().map(|&l| l as f64 - max - sum.ln()).collect()
}

/// 上文最后一个词（按语言模型切词）；上文不是以汉字结尾就当句首。
fn last_word(context: &str, model: &dyn LanguageModel) -> Option<String> {
    let last = context.chars().last()?;
    if !('\u{4e00}'..='\u{9fff}').contains(&last) {
        return None;
    }
    segment_text(context, model)?.pop()?.pop()
}

/// ln P(文本 | 上一个词)：按语言模型切词后逐词累加，不认识的按罕见单字算。
fn text_log_prob(previous: Option<&str>, text: &str, model: &dyn LanguageModel) -> f64 {
    let Some(clauses) = segment_text(text, model) else {
        return UNKNOWN_LOG_PROB * text.chars().count() as f64;
    };
    let mut previous = previous.map(str::to_owned);
    let mut total = 0.0;
    for words in clauses {
        for word in words {
            total += model
                .log_prob(previous.as_deref(), &word)
                .unwrap_or(UNKNOWN_LOG_PROB);
            previous = Some(word);
        }
    }
    total
}

#[cfg(test)]
mod tests;
