//! 双拼万象式直接辅码：字节偏移音节-辅码 DAG 词图、候选拼装、整句词序列与精确消费计算。
//!
//! 双拼下每个音节固定 2 键：
//! - 常规音节边：2 键无辅码（`ni`），代价 0；
//! - 直接辅码边：2 键双拼 + 第 3 键作 1 位辅码（`nir` → `ni[r]`），带均衡代价 [`DIRECT_AUX_PENALTY`]，
//!   避免正常 3 字双拼（`2+2+2`）被偶然的 2 字直接辅码（`3+3`）抢走；
//! - 聚拢锁字边：4 键 + 聚拢键（如 `nirf/` → `ni[rf]`），显式锁定为「2 码双拼 + 2 码辅码」单字，代价 0；
//! - 末尾残缺边：句末或 `'` 前落单的 1 键声母前缀（`r…`），带 [`TRAILING_PARTIAL_PENALTY`]，
//!   使 3 键 `nir` 与 5 键 `nirhc` 等完整直接辅码自然压过末尾残缺切分，同时 4 键 `nihc` 仍稳选 `2+2`。

mod graph;

use std::borrow::Cow;
use std::collections::HashSet;
use std::time::{Duration, Instant};

use graph::{locked_miss_display, resolve_path_edges, skip_apostrophes};

use crate::engine::{
    ALTERNATE_MIN_SYLLABLES, CHOICE_SENTENCE_CANDIDATES, Learner, MAX_CANDIDATES,
    SENTENCE_CANDIDATES,
};
use crate::parser::{Segmentation, Syllable};
use crate::ranking;
use crate::sentence::{self, SentenceWord};
use crate::{Candidate, CandidateKind, CandidateList, Engine, ParseError, Query, Timings};

/// 未锁定的 3 键直接辅码边（2 键双拼 + 1 键辅码）的长度均衡代价：
/// `3+3`（2 音节）比 `2+2+2`（3 音节）少一次 bigram 转移（约 +6～+10）；每条 3 键边扣这个代价后，
/// 正常 3 字双拼整句稳居首选，同时有意敲出的 `3+3` 词/句仍能胜过无意义的 3 音节乱切。
pub(super) const DIRECT_AUX_PENALTY: f64 = 5.0;

/// 句末落单 1 键残缺声母边的代价：高于 [`DIRECT_AUX_PENALTY`]，使 3 键 `nir` / 5 键 `nirhc`
/// 的完整直接辅码切分优先于带残缺音节的切分，同时 4 键 `nihc`（0 代价）稳胜 `3+1`（两项之和）。
pub(super) const TRAILING_PARTIAL_PENALTY: f64 = 8.0;

/// `[general] aux_code_weighting` 开启且聚拢锁字无命中时的兜底边代价：保留整句不断裂，但排在命中辅码之后。
pub(super) const LOCKED_FALLBACK_PENALTY: f64 = 12.0;

/// 最近一次直接辅码查询里每个候选对应的作用域字节消费量，供上屏时精确 `drain_prefix`。
#[derive(Debug, Clone, Default)]
pub(in crate::engine) struct DirectAuxSnapshot {
    pub scope: String,
    pub consumptions: Vec<(String, CandidateKind, Vec<String>, usize)>,
}

/// 直接辅码字节偏移 DAG 上的一条逻辑音节边。
#[derive(Debug, Clone)]
pub(super) struct DirectEdge {
    pub(super) to: usize,
    pub(super) pinyin: String,
    pub(super) complete: bool,
    pub(super) aux: Option<String>,
    pub(super) locked: bool,
    pub(super) penalty: f64,
}

impl Engine {
    /// 这段作用域是否需要进入直接辅码 DAG：1–2 键不可能含 3 键辅码或 4 键聚拢锁，直接走常规路径零开销。
    pub(super) fn should_use_direct_aux(&self, keys: &str) -> bool {
        self.direct_aux_active() && keys.len() >= 3
    }

    /// 双拼直接辅码查询入口：在字节偏移 DAG 上求最优路径；若最优路径未用任何辅码边且无聚拢锁，
    /// 直接退回 [`Self::query_phonetic_standard`]，确保普通双拼与原行为逐条一致。
    pub(super) fn query_direct_aux(
        &self,
        keys: &str,
        rest: String,
        start: Instant,
    ) -> Result<Query, ParseError> {
        let Some(layout) = self.shuangpin.as_deref() else {
            return self.query_phonetic_standard(keys, rest, start);
        };
        let trimmed = keys.trim_start_matches('\'');
        let offset = keys.len() - trimmed.len();
        if trimmed.len() < 3 {
            return self.query_phonetic_standard(keys, rest, start);
        }

        let direct_edges = self.build_direct_aux_edges(trimmed, layout);
        let has_gather_lock = trimmed.contains(self.aux_gather_key);
        let last_gather_end = trimmed
            .rfind(self.aux_gather_key)
            .map(|pos| skip_apostrophes(trimmed.as_bytes(), pos + 1));

        let want = if self.has_choice_model() {
            CHOICE_SENTENCE_CANDIDATES
        } else {
            SENTENCE_CANDIDATES
        };
        let mut paths = self.direct_aux_lattice_paths(trimmed, &direct_edges, want, false);

        // 聚拢锁字单元本身无命中：加权模式放宽锁字约束兜底，默认筛选模式若整个开头就锁空则留空候选等待退格
        let lock_missed =
            last_gather_end.is_some_and(|need| paths.first().is_none_or(|path| path.end < need));
        let mut relaxed_locked = false;
        if lock_missed && self.aux_weighting {
            paths = self.direct_aux_lattice_paths(trimmed, &direct_edges, want, true);
            relaxed_locked = true;
        } else if lock_missed && paths.is_empty() {
            let (seg, syl_aux, tail) =
                locked_miss_display(trimmed, layout, &self.fuzzy, self.aux_gather_key);
            return Ok(Query {
                segmentations: seg.into_iter().collect(),
                spelled: 0,
                candidates: CandidateList { items: Vec::new() },
                tail,
                text: self.composition.text().to_owned(),
                cursor: self.composition.cursor(),
                rest,
                decoded_keys: true,
                shuangpin_raw_preedit: self.shuangpin_raw_preedit,
                shuangpin_raw_window: self.shuangpin_raw_window,
                typed_display: None,
                typed_case: None,
                pinyin_choices: Vec::new(),
                correction: None,
                aux: None,
                syllable_aux: syl_aux,
                held: String::new(),
                timings: Timings {
                    parse: start.elapsed(),
                    lookup: Duration::ZERO,
                    rank: Duration::ZERO,
                },
            });
        }

        if paths.is_empty() {
            return self.query_phonetic_standard(keys, rest, start);
        }

        let lead_edges =
            resolve_path_edges(&direct_edges, &paths[0], self.fuzzy_edge_map(&direct_edges));
        let uses_aux = lead_edges.iter().any(|edge| edge.aux.is_some());

        // 最优路径完全没用辅码边、输入也不含聚拢锁：退回标准双拼管线，零回归
        if !has_gather_lock && !uses_aux {
            return self.query_phonetic_standard(keys, rest, start);
        }

        // 双拼 + 全拼混输开启且未显式聚拢锁字：全拼整段切得完且整句得分更高时让全拼胜出（如 `beijing`）
        if self.shuangpin_full_pinyin
            && !has_gather_lock
            && self.full_pinyin_beats_direct(keys, paths[0].conversion.score)
        {
            return self.query_phonetic_standard(keys, rest, start);
        }

        let parse = start.elapsed();
        let lookup_start = Instant::now();

        // 神经重打分：有多条直接辅码路径时保留重排能力
        if paths.len() > 1 && self.reranks_paths() {
            let floor = paths[0].conversion.score - self.neural_margin;
            paths.retain(|p| p.conversion.score >= floor);
            let mut conversions: Vec<sentence::Conversion> =
                paths.iter().map(|p| p.conversion.clone()).collect();
            let pinyin_keys: String = lead_edges.iter().map(|e| e.pinyin.as_str()).collect();
            self.rescore_paths(&mut conversions, &pinyin_keys);
            let mut reordered = Vec::with_capacity(conversions.len());
            for conv in conversions {
                if let Some(pos) = paths.iter().position(|p| p.conversion.text == conv.text) {
                    reordered.push(paths.remove(pos));
                }
            }
            paths = reordered;
        }

        let lead_end = paths[0].end;
        let tail = &trimmed[lead_end..];
        let lead_seg = Segmentation {
            syllables: lead_edges
                .iter()
                .map(|edge| {
                    if edge.complete {
                        Syllable::complete(&edge.pinyin)
                    } else {
                        Syllable::partial(&edge.pinyin)
                    }
                })
                .collect(),
        };
        let syllable_aux: Vec<Option<String>> =
            lead_edges.iter().map(|edge| edge.aux.clone()).collect();

        let mut segmentations = vec![lead_seg];
        let mut items: Vec<Candidate> = Vec::new();
        let mut consumptions: Vec<(String, CandidateKind, Vec<String>, usize)> = Vec::new();
        let mut seen_texts: HashSet<String> = HashSet::new();

        let log_total = (self.total_frequency() as f64).max(1.0).ln();

        if lead_edges.len() == 1 {
            // 单字直接辅码（3 键 `nir` 或 5 键聚拢锁字 `nirf/`）
            let edge = lead_edges[0];
            let consumed = offset + edge.to;
            let mut matched = self.lookup_direct_span(&[edge], false, log_total);
            if matched.is_empty() && relaxed_locked && edge.locked {
                let relaxed = DirectEdge {
                    aux: None,
                    ..edge.clone()
                };
                matched = self.lookup_direct_span(&[&relaxed], false, log_total);
            }
            for (candidate, _) in matched {
                if seen_texts.insert(candidate.text.clone()) {
                    consumptions.push((
                        candidate.text.clone(),
                        candidate.kind,
                        candidate.syllables.clone(),
                        consumed,
                    ));
                    items.push(candidate);
                }
            }
            // 未锁定的 3 键输入（如 `nir` / `nih`）：把普通双拼读法（`ni + r…` 词与剩余 `ni` 单字）接在后面，
            // 让用户既能空格上屏直接辅码单字，也能选两字词或按 2 键退回
            if !edge.locked {
                let plain = layout.decode_fuzzy(trimmed, &self.fuzzy);
                if let Some(plain_seg) = plain.segmentation() {
                    if plain_seg.syllables != segmentations[0].syllables {
                        segmentations.push(plain_seg.clone());
                    }
                    let plain_patterns = plain_seg.patterns();
                    let expanded = self.fuzzy.expand(&plain_patterns);
                    let positions = expanded.positions();
                    let mut plain_words = self.rank_direct_matches(
                        self.lookup_all(&positions),
                        &plain_seg.joined(""),
                        None,
                        log_total,
                    );
                    plain_words.truncate(MAX_CANDIDATES);
                    for hit in plain_words {
                        if seen_texts.insert(hit.text.to_owned()) {
                            let cand = self.build_direct_candidate(&hit, None);
                            consumptions.push((
                                cand.text.clone(),
                                cand.kind,
                                cand.syllables.clone(),
                                keys.len(),
                            ));
                            items.push(cand);
                        }
                    }
                }
                // 补上未被辅码命中的原音节单字（消费 2 键）
                let plain_edge = DirectEdge {
                    aux: None,
                    locked: false,
                    ..edge.clone()
                };
                let singles = self.lookup_direct_span(&[&plain_edge], false, log_total);
                for (cand, _) in singles.into_iter().take(ranking::FIRST_SYLLABLE_CHARS_KEPT) {
                    if seen_texts.insert(cand.text.clone()) {
                        consumptions.push((
                            cand.text.clone(),
                            cand.kind,
                            cand.syllables.clone(),
                            offset + 2,
                        ));
                        items.push(cand);
                    }
                }
            }
        } else {
            // 多音节整词 / 整句（如 `nirhc`、`nirhcn`、`womfnirhc`、`womfnirf/hc`）
            let whole_words = self.lookup_direct_span(&lead_edges, true, log_total);
            let mut whole_candidates: Vec<Candidate> = Vec::new();
            let mut whole_seen: HashSet<String> = HashSet::new();
            for (cand, _) in whole_words {
                if whole_seen.insert(cand.text.clone()) {
                    whole_candidates.push(cand);
                }
            }

            let wanted_sentences = if lead_edges.len() >= ALTERNATE_MIN_SYLLABLES {
                if self.has_choice_model() {
                    want
                } else {
                    crate::engine::query::converting::sentence_display_limit(lead_edges.len())
                }
            } else {
                1
            };
            let mut sentence_cands: Vec<(Candidate, usize)> = Vec::new();
            for (rank, path) in paths.iter().enumerate() {
                if sentence_cands.len() >= wanted_sentences {
                    break;
                }
                if path.conversion.has_placeholder() {
                    if rank == 0 {
                        break;
                    }
                    continue;
                }
                let kind = if path.conversion.word_count() >= 2 {
                    CandidateKind::Sentence
                } else {
                    CandidateKind::Chinese
                };
                if sentence_cands
                    .iter()
                    .any(|(c, _)| c.text == path.conversion.text)
                {
                    continue;
                }
                let aux_code = self
                    .aux_show
                    .then(|| self.matching_code(&path.conversion.text, ""))
                    .flatten()
                    .map(Cow::into_owned);
                sentence_cands.push((
                    Candidate {
                        text: path.conversion.text.clone(),
                        kind,
                        syllables: path.conversion.syllables.clone(),
                        reading: None,
                        translation: None,
                        aux_code,
                    },
                    offset + path.end,
                ));
            }

            // 若词级整词命中且与首条路径文本相同，保留整词（Chinese）顺序并把其他整词紧跟其后；
            // 若首条路径是整句，且用户显式选过某个整词压过整句，则整词排在整句前
            let lead_input: String = lead_edges.iter().map(|e| e.pinyin.as_str()).collect();
            let lead_sentence_choice = sentence_cands
                .first()
                .map_or(0, |(c, _)| self.learner.choice_weight(&lead_input, &c.text));
            let word_beats_sentence = whole_candidates.first().is_some_and(|w| {
                sentence_cands
                    .first()
                    .is_some_and(|(s, _)| s.kind == CandidateKind::Sentence && s.text != w.text)
                    && self.chosen_word_beats_sentence(
                        w,
                        self.learner.choice_weight(&lead_input, &w.text),
                        lead_sentence_choice,
                    )
            });

            if word_beats_sentence && let Some(top_word) = whole_candidates.first().cloned() {
                seen_texts.insert(top_word.text.clone());
                consumptions.push((
                    top_word.text.clone(),
                    top_word.kind,
                    top_word.syllables.clone(),
                    offset + lead_end,
                ));
                items.push(top_word);
            }

            for (cand, consumed) in sentence_cands {
                if seen_texts.insert(cand.text.clone()) {
                    consumptions.push((
                        cand.text.clone(),
                        cand.kind,
                        cand.syllables.clone(),
                        consumed,
                    ));
                    items.push(cand);
                }
            }

            for cand in whole_candidates {
                if seen_texts.insert(cand.text.clone()) {
                    consumptions.push((
                        cand.text.clone(),
                        cand.kind,
                        cand.syllables.clone(),
                        offset + lead_end,
                    ));
                    items.push(cand);
                }
            }

            // 前缀候选（支持逐词分步上屏，精确按前缀末尾边的 `to` 消费字节）
            for prefix_len in (1..lead_edges.len()).rev() {
                let prefix_edges = &lead_edges[..prefix_len];
                let consumed = offset + prefix_edges[prefix_len - 1].to;
                let prefix_hits = self.lookup_direct_span(prefix_edges, true, log_total);
                let cap = if prefix_len == 1 {
                    ranking::FIRST_SYLLABLE_CHARS_KEPT
                } else {
                    MAX_CANDIDATES.saturating_sub(items.len())
                };
                for (cand, _) in prefix_hits.into_iter().take(cap) {
                    if items.len() >= MAX_CANDIDATES {
                        break;
                    }
                    if seen_texts.insert(cand.text.clone()) {
                        consumptions.push((
                            cand.text.clone(),
                            cand.kind,
                            cand.syllables.clone(),
                            consumed,
                        ));
                        items.push(cand);
                    }
                }
            }
        }

        let lookup = lookup_start.elapsed();
        let rank_start = Instant::now();

        // 附加候选：未显式聚拢锁字时照常补英文、快捷、emoji（并保护 `hello` 等双拼解不动的精确英文词）
        if !has_gather_lock {
            let plain = layout.decode_fuzzy(trimmed, &self.fuzzy);
            let plain_tail_non_empty = !plain.tail().is_empty();
            let has_whole_multi_char = items.iter().any(|c| {
                c.kind == CandidateKind::Chinese
                    && c.syllables.len() == lead_edges.len()
                    && c.text.chars().count() >= 2
            });
            let english_unlikely = plain_tail_non_empty && !has_whole_multi_char;
            let has_whole_word = items
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && c.syllables.len() == lead_edges.len());
            let suppress_completions = lead_end == trimmed.len() || has_whole_word;
            self.insert_english(
                &mut items,
                english_unlikely,
                has_whole_word,
                suppress_completions,
            );
            self.place_english(&mut items);
            self.insert_shortcuts(&mut items, keys);
            self.insert_emoji(&mut items);
            self.insert_keyword_shortcuts(&mut items);
        }

        let rank = rank_start.elapsed();

        *self.direct_aux_consumptions.borrow_mut() = DirectAuxSnapshot {
            scope: keys.to_owned(),
            consumptions,
        };

        Ok(Query {
            segmentations,
            spelled: 0,
            candidates: CandidateList { items },
            tail: tail.to_owned(),
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: true,
            shuangpin_raw_preedit: self.shuangpin_raw_preedit,
            shuangpin_raw_window: self.shuangpin_raw_window,
            typed_display: None,
            typed_case: None,
            pinyin_choices: Vec::new(),
            correction: None,
            aux: None,
            syllable_aux,
            held: String::new(),
            timings: Timings {
                parse,
                lookup,
                rank,
            },
        })
    }

    /// 上屏直接辅码整句时恢复其词序列（喂入个人 n-gram 转移学习）。
    pub(in crate::engine) fn direct_aux_sentence_words(
        &self,
        scope: &str,
        text: &str,
    ) -> Option<Vec<SentenceWord>> {
        let layout = self.shuangpin.as_deref()?;
        let trimmed = scope.trim_start_matches('\'');
        if trimmed.len() < 3 {
            return None;
        }
        let direct_edges = self.build_direct_aux_edges(trimmed, layout);
        let want = CHOICE_SENTENCE_CANDIDATES.max(SENTENCE_CANDIDATES);
        let paths = self.direct_aux_lattice_paths(trimmed, &direct_edges, want, false);
        paths
            .into_iter()
            .find(|path| path.conversion.text == text)
            .map(|path| path.conversion.words)
            .or_else(|| {
                if self.aux_weighting && trimmed.contains(self.aux_gather_key) {
                    self.direct_aux_lattice_paths(trimmed, &direct_edges, want, true)
                        .into_iter()
                        .find(|path| path.conversion.text == text)
                        .map(|path| path.conversion.words)
                } else {
                    None
                }
            })
    }

    /// 兜底消费计算：当调用方未先查 `query()` 直接 `commit()` 时，按直接辅码 DAG 匹配候选并算字节数。
    pub(in crate::engine) fn direct_aux_consumed_fallback(
        &self,
        keys: &str,
        candidate: &Candidate,
    ) -> Option<(usize, String)> {
        let layout = self.shuangpin.as_deref()?;
        let trimmed = keys.trim_start_matches('\'');
        let offset = keys.len() - trimmed.len();
        if trimmed.len() < 3 || candidate.syllables.is_empty() {
            return None;
        }
        let direct_edges = self.build_direct_aux_edges(trimmed, layout);
        let paths = self.direct_aux_lattice_paths(trimmed, &direct_edges, 1, false);
        let lead = paths.first()?;
        let lead_edges =
            resolve_path_edges(&direct_edges, lead, self.fuzzy_edge_map(&direct_edges));
        if candidate.syllables.len() <= lead_edges.len()
            && lead_edges
                .iter()
                .zip(&candidate.syllables)
                .all(|(edge, syl)| {
                    if edge.complete {
                        edge.pinyin == *syl
                            || self.fuzzy.readings(&edge.pinyin).iter().any(|r| r == syl)
                    } else {
                        syl.starts_with(&edge.pinyin)
                    }
                })
        {
            let consumed = offset + lead_edges[candidate.syllables.len() - 1].to;
            let input = candidate.syllables.concat();
            return Some((consumed, input));
        }
        None
    }
}
