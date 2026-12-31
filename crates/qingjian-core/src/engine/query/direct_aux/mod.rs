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

use graph::{locked_miss_display, raw_keys_for_edges, resolve_path_edges, skip_apostrophes};

use crate::engine::{
    ALTERNATE_MIN_SYLLABLES, CHOICE_SENTENCE_CANDIDATES, Learner, MAX_CANDIDATES,
    SENTENCE_CANDIDATES,
};
use crate::parser::{Segmentation, Syllable};
use crate::ranking;
use crate::sentence::{self, SentenceWord};
use crate::{Candidate, CandidateKind, CandidateList, Engine, ParseError, Query, Timings};

/// 未锁定的 3 键直接辅码边（2 键双拼 + 1 键辅码）的长度均衡代价：
/// 单个 3 键边扣这个代价，平衡少一次音节转移的天然分差；多字词库词同时满足 ≥2 个未锁定辅码边
/// （如双字词 `ABxCDy` 的 `3+3`）时通过 `aux_word_relief` 只收一份代价，避免真双字词被无意义的 3 音节乱切压垮，
/// 同时把两字拆成散单字的偶然 `3+3` 仍按两条边计罚（`7.0`），保住长句正常双拼不误触发。
pub(super) const DIRECT_AUX_PENALTY: f64 = 3.5;

/// 纯音码最优路径略胜直接辅码整词时，允许把该直接辅码整词补到第 2 位备选的最大分差（nat）。
const DIRECT_AUX_ALT_MAX_GAP: f64 = 6.0;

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
    /// 本次查询是否以直接辅码为主路径：`true` 时选词重排只比吃满整段作用域的辅码候选，
    /// `false` 时仅表示在标准双拼结果里顺带插了第 2 位直接辅码备选词（选词重排跳过它、其余按标准双拼排）。
    pub strict_choice_filter: bool,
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

    /// `keys` 按直接辅码切出的音节分隔开的显示串（`nirhc` → `nir'hc`）。锁字没有对得上的字时放宽锁字再切，
    /// 分隔不会忽有忽无；没在用直接辅码、或最优路径没用到辅码时为 `None`，照双拼的音节切。
    pub(in crate::engine) fn direct_aux_raw_keys(&self, keys: &str) -> Option<String> {
        if !self.should_use_direct_aux(keys) {
            return None;
        }
        let trimmed = keys.trim_start_matches('\'');
        let edges = self.build_direct_aux_edges(trimmed, self.shuangpin.as_deref()?);
        let locked = trimmed.rfind(self.aux_gather_key);
        let path = [false, true].into_iter().find_map(|relaxed| {
            self.direct_aux_lattice_paths(trimmed, &edges, 1, relaxed)
                .into_iter()
                .next()
                .filter(|path| relaxed || locked.is_none_or(|at| path.end > at))
        })?;
        let lead = resolve_path_edges(&edges, &path, self.fuzzy_edge_map(&edges));
        if !lead.iter().any(|edge| edge.aux.is_some())
            || (self.shuangpin_full_pinyin
                && locked.is_none()
                && self.full_pinyin_beats_direct(keys, path.conversion.score))
        {
            return None;
        }
        Some(raw_keys_for_edges(keys, keys.len() - trimmed.len(), &lead))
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
                raw_display: self.shuangpin_raw_display(None, || {
                    let keys = self
                        .direct_aux_raw_keys(keys)
                        .unwrap_or_else(|| keys.to_owned());
                    (keys, false)
                }),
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

        let fuzzy_map = self.fuzzy_edge_map(&direct_edges);
        let lead_edges = resolve_path_edges(&direct_edges, &paths[0], fuzzy_map.clone());
        let uses_aux = lead_edges.iter().any(|edge| edge.aux.is_some());

        // 最优路径完全没用辅码边、输入也不含聚拢锁：退回标准双拼管线（零回归）；
        // 若词图里同时存在覆盖整段的直接辅码词库整词（如 6 键 `3+3` 双字词与 3 字强词撞码），
        // 把它不挤占首选地补到第 2 位，并登记精确消费量，避免用户敲了双字辅码却完全看不到该词。
        if !has_gather_lock && !uses_aux {
            let lead_score = paths[0].conversion.score;
            let alt_word = paths[1..]
                .iter()
                .find_map(|path| {
                    if path.end != trimmed.len()
                        || path.conversion.has_placeholder()
                        || path.conversion.word_count() != 1
                        || lead_score - path.conversion.score > DIRECT_AUX_ALT_MAX_GAP
                    {
                        return None;
                    }
                    let edges = resolve_path_edges(&direct_edges, path, fuzzy_map.clone());
                    let used = edges.iter().any(|edge| edge.aux.is_some());
                    used.then(|| {
                        let aux_code = self
                            .aux_show
                            .then(|| self.matching_code(&path.conversion.text, ""))
                            .flatten()
                            .map(Cow::into_owned);
                        Candidate {
                            text: path.conversion.text.clone(),
                            kind: CandidateKind::Chinese,
                            syllables: path.conversion.syllables.clone(),
                            reading: None,
                            translation: None,
                            aux_code,
                            comment: None,
                            misreading: Vec::new(),
                        }
                    })
                })
                .or_else(|| self.direct_aux_six_key_word_alt(&direct_edges, trimmed));
            let mut query = self.query_phonetic_standard(keys, rest, start)?;
            if let Some(alt) = alt_word
                && !query
                    .candidates
                    .items
                    .iter()
                    .any(|item| item.text == alt.text)
            {
                let insert_at = usize::from(!query.candidates.items.is_empty());
                let record = (
                    alt.text.clone(),
                    alt.kind,
                    alt.syllables.clone(),
                    keys.len(),
                );
                query.candidates.items.insert(insert_at, alt);
                *self.direct_aux_consumptions.borrow_mut() = DirectAuxSnapshot {
                    scope: keys.to_owned(),
                    consumptions: vec![record],
                    strict_choice_filter: false,
                };
            }
            return Ok(query);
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
            // 沿确定的 `lead_edges` 跑多前驱 N-best（带知意字分布 emission 与同长度神经重排），
            // 避免 DAG 单前驱回溯只剩末词变化、拿不到句中同音备选。
            let nbest = self.direct_aux_nbest_conversions(
                &lead_edges,
                relaxed_locked,
                wanted_sentences.max(if self.generates_sentences() {
                    crate::engine::rescoring::FUSION_RESCORED
                } else {
                    1
                }),
            );
            let mut sentence_cands: Vec<(Candidate, usize)> = Vec::new();
            let push_conversion =
                |conv: &sentence::Conversion,
                 consumed: usize,
                 out: &mut Vec<(Candidate, usize)>| {
                    if conv.has_placeholder() || out.iter().any(|(c, _)| c.text == conv.text) {
                        return;
                    }
                    let kind = if conv.word_count() >= 2 {
                        CandidateKind::Sentence
                    } else {
                        CandidateKind::Chinese
                    };
                    let aux_code = self
                        .aux_show
                        .then(|| self.matching_code(&conv.text, ""))
                        .flatten()
                        .map(Cow::into_owned);
                    out.push((
                        Candidate {
                            text: conv.text.clone(),
                            kind,
                            syllables: conv.syllables.clone(),
                            reading: None,
                            translation: None,
                            aux_code,
                            comment: None,
                            misreading: Vec::new(),
                        },
                        consumed,
                    ));
                };
            if !nbest.is_empty() {
                let cap = wanted_sentences.max(if self.generates_sentences() {
                    crate::engine::rescoring::FUSION_RESCORED
                } else {
                    1
                });
                for conv in &nbest {
                    if sentence_cands.len() >= cap {
                        break;
                    }
                    push_conversion(conv, offset + lead_end, &mut sentence_cands);
                }
            } else {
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
                    push_conversion(&path.conversion, offset + path.end, &mut sentence_cands);
                }
            }

            // 接了生成器（含章·通变）且整段解完时，用解码全拼生成并严格按逐字辅码约束过滤后，
            // 与辅码词图 N-best 联合打分排序：既不违背任何辅码，又发挥通变对句中非辅码音节的纠偏能力。
            if self.generates_sentences()
                && tail.is_empty()
                && lead_edges.iter().all(|e| e.complete)
                && !sentence_cands.is_empty()
            {
                let aux_constraints: Vec<Option<&str>> = lead_edges
                    .iter()
                    .map(|e| {
                        if relaxed_locked && e.locked {
                            None
                        } else {
                            e.aux.as_deref()
                        }
                    })
                    .collect();
                let raw_sentences: Vec<Candidate> =
                    sentence_cands.iter().map(|(c, _)| c.clone()).collect();
                let mut generated = self.generated_sentence_candidates(
                    &segmentations[0],
                    keys,
                    false,
                    true,
                    &raw_sentences,
                );
                generated
                    .candidates
                    .retain(|(c, _)| self.matches_span_aux(&c.text, &aux_constraints));
                if generated.clean {
                    let mut dummy_items: Vec<Candidate> = Vec::new();
                    let lead_syllables: Vec<String> =
                        lead_edges.iter().map(|e| e.pinyin.clone()).collect();
                    let fused = self.fuse_generated_and_lattice(
                        &mut dummy_items,
                        0,
                        &segmentations[0],
                        &generated.model_keys,
                        generated.mode,
                        generated.candidates,
                        raw_sentences,
                        !generated.lead,
                    );
                    if !fused.is_empty() {
                        sentence_cands = fused
                            .into_iter()
                            .take(wanted_sentences)
                            .map(|mut cand| {
                                if cand.syllables.is_empty() {
                                    cand.syllables = lead_syllables.clone();
                                }
                                (cand, offset + lead_end)
                            })
                            .collect();
                    }
                }
            }
            sentence_cands.truncate(wanted_sentences);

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
            strict_choice_filter: true,
        };

        let raw_display = self.shuangpin_raw_display(items.first(), || {
            let pending =
                lead_end == trimmed.len() && lead_edges.last().is_some_and(|edge| !edge.complete);
            // 锁字落空时主路径停在锁字之前，后面的键另外按放宽锁字的路径切
            let shown = lock_missed
                .then(|| self.direct_aux_raw_keys(keys))
                .flatten()
                .unwrap_or_else(|| raw_keys_for_edges(keys, offset, &lead_edges));
            (shown, pending)
        });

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
            raw_display,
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
        if let Some(found) = paths
            .iter()
            .find(|path| path.conversion.text == text)
            .map(|path| path.conversion.words.clone())
        {
            return Some(found);
        }
        if let Some(lead) = paths.first() {
            let lead_edges =
                resolve_path_edges(&direct_edges, lead, self.fuzzy_edge_map(&direct_edges));
            if lead_edges.len() >= 2
                && let Some(found) = self
                    .direct_aux_nbest_conversions(&lead_edges, false, want)
                    .into_iter()
                    .find(|conv| conv.text == text)
            {
                return Some(found.words);
            }
        }
        if self.aux_weighting && trimmed.contains(self.aux_gather_key) {
            self.direct_aux_lattice_paths(trimmed, &direct_edges, want, true)
                .into_iter()
                .find(|path| path.conversion.text == text)
                .map(|path| path.conversion.words)
        } else {
            None
        }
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
