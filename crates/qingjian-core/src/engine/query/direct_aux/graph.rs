//! 双拼直接辅码的字节偏移音节-辅码 DAG 构造、词图搜索与词级辅码查词排序。

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;

use qingjian_dictionary::{Match, SyllablePattern};

use super::{DIRECT_AUX_PENALTY, DirectEdge, LOCKED_FALLBACK_PENALTY, TRAILING_PARTIAL_PENALTY};
use crate::engine::choice::char_emission;
use crate::engine::{Learner, MAX_CANDIDATES, RESCORE_PATHS};
use crate::parser::{Segmentation, Syllable};
use crate::ranking::FUZZY_PENALTY;
use crate::sentence::{self, Conversion, LatticeEdge, LatticePath, SearchInput};
use crate::shuangpin::Layout;
use crate::{Candidate, CandidateKind, Engine, parser};

impl Engine {
    /// 构造字节偏移音节-辅码 DAG 的逻辑边表。
    pub(super) fn build_direct_aux_edges(
        &self,
        trimmed: &str,
        layout: &Layout,
    ) -> Vec<Vec<DirectEdge>> {
        let bytes = trimmed.as_bytes();
        let n = bytes.len();
        let gather = self.aux_gather_key as u8;
        let mut graph: Vec<Vec<DirectEdge>> = vec![Vec::new(); n];

        // 预先标出所有「4 码 + 聚拢键」原子锁字区间 `[start .. start + 5)`：
        // 区间内只走锁字边，未锁定边既不能从区间内出发，也不能落入区间内部（只允许恰好停在区间起点）。
        let mut locked_spans: Vec<(usize, usize)> = Vec::new();
        for pos in 0..n {
            if bytes[pos] == gather
                && pos >= 4
                && bytes[pos - 4..pos]
                    .iter()
                    .all(|&b| b != b'\'' && b != gather)
                && bytes[pos - 2].is_ascii_lowercase()
                && bytes[pos - 1].is_ascii_lowercase()
                && layout
                    .pair(bytes[pos - 4] as char, bytes[pos - 3] as char, &self.fuzzy)
                    .is_some()
            {
                locked_spans.push((pos - 4, pos + 1));
            }
        }
        let inside_locked = |pos: usize| locked_spans.iter().any(|&(s, e)| pos >= s && pos < e);
        let enters_locked = |from: usize, to_raw: usize| {
            locked_spans
                .iter()
                .any(|&(s, e)| from < s && to_raw > s && to_raw <= e)
        };

        for i in 0..n {
            if bytes[i] == b'\'' || bytes[i] == gather {
                continue;
            }
            // 1. 聚拢锁字边：4 键（2 码双拼 + 2 码辅码）紧跟聚拢键
            if locked_spans.iter().any(|&(s, _)| s == i)
                && let Some(pinyin) =
                    layout.pair(bytes[i] as char, bytes[i + 1] as char, &self.fuzzy)
            {
                let aux = trimmed[i + 2..i + 4].to_owned();
                let to = skip_apostrophes(bytes, i + 5);
                graph[i].push(DirectEdge {
                    to,
                    pinyin,
                    complete: true,
                    aux: Some(aux),
                    locked: true,
                    penalty: 0.0,
                });
                continue;
            }
            if inside_locked(i) {
                continue;
            }
            // 2. 常规 2 键双拼音节边
            if i + 2 <= n
                && !enters_locked(i, i + 2)
                && bytes[i + 1] != b'\''
                && bytes[i + 1] != gather
                && let Some(pinyin) =
                    layout.pair(bytes[i] as char, bytes[i + 1] as char, &self.fuzzy)
            {
                let to = skip_apostrophes(bytes, i + 2);
                graph[i].push(DirectEdge {
                    to,
                    pinyin,
                    complete: true,
                    aux: None,
                    locked: false,
                    penalty: 0.0,
                });
            }
            // 3. 3 键直接辅码边（2 键双拼 + 1 键小写辅码，且不侵入聚拢锁字区间）
            if i + 3 <= n
                && !enters_locked(i, i + 3)
                && bytes[i + 1] != b'\''
                && bytes[i + 1] != gather
                && bytes[i + 2].is_ascii_lowercase()
                && bytes.get(i + 3).copied() != Some(gather)
                && let Some(pinyin) =
                    layout.pair(bytes[i] as char, bytes[i + 1] as char, &self.fuzzy)
            {
                let aux = trimmed[i + 2..i + 3].to_owned();
                let to = skip_apostrophes(bytes, i + 3);
                graph[i].push(DirectEdge {
                    to,
                    pinyin,
                    complete: true,
                    aux: Some(aux),
                    locked: false,
                    penalty: DIRECT_AUX_PENALTY,
                });
            }
            // 4. 句末或隔音符前的落单 1 键残缺声母边
            if (i + 1 == n || bytes[i + 1] == b'\'')
                && !enters_locked(i, i + 1)
                && let Some(partial) = layout.partial(bytes[i] as char)
            {
                let to = skip_apostrophes(bytes, i + 1);
                graph[i].push(DirectEdge {
                    to,
                    pinyin: partial,
                    complete: false,
                    aux: None,
                    locked: false,
                    penalty: TRAILING_PARTIAL_PENALTY,
                });
            }
        }
        graph
    }

    /// 跑一次带逐字辅码约束的 DAG Viterbi。
    pub(super) fn direct_aux_lattice_paths(
        &self,
        _trimmed: &str,
        direct_edges: &[Vec<DirectEdge>],
        want: usize,
        relax_locked: bool,
    ) -> Vec<LatticePath> {
        struct ExpandedEdge<'a> {
            edge_idx: usize,
            to: usize,
            penalty: f64,
            aux: Option<&'a str>,
            texts: Vec<String>,
        }
        let n = direct_edges.len();
        let mut expanded_storage: Vec<Vec<ExpandedEdge<'_>>> = (0..n).map(|_| Vec::new()).collect();
        for (v, edges) in direct_edges.iter().enumerate() {
            for (edge_idx, edge) in edges.iter().enumerate() {
                let aux = if relax_locked && edge.locked {
                    None
                } else {
                    edge.aux.as_deref()
                };
                let base_penalty = if relax_locked && edge.locked {
                    LOCKED_FALLBACK_PENALTY
                } else {
                    edge.penalty
                };
                let pattern = if edge.complete {
                    SyllablePattern::complete(&edge.pinyin)
                } else {
                    SyllablePattern::prefix(&edge.pinyin)
                };
                expanded_storage[v].push(ExpandedEdge {
                    edge_idx,
                    to: edge.to,
                    penalty: base_penalty,
                    aux,
                    texts: vec![edge.pinyin.clone()],
                });
                let expanded = self.fuzzy.expand(&[pattern]);
                if let Some(alts) = expanded.positions().into_iter().next() {
                    let fuzzy_only: Vec<String> = alts
                        .into_iter()
                        .filter(|p| p.text != edge.pinyin)
                        .map(|p| p.text.to_owned())
                        .collect();
                    if !fuzzy_only.is_empty() {
                        expanded_storage[v].push(ExpandedEdge {
                            edge_idx,
                            to: edge.to,
                            penalty: base_penalty + FUZZY_PENALTY,
                            aux,
                            texts: fuzzy_only,
                        });
                    }
                }
            }
        }

        let mut graph: Vec<Vec<LatticeEdge<'_>>> = vec![Vec::new(); n];
        for (v, entries) in expanded_storage.iter().enumerate() {
            for entry in entries {
                let complete = direct_edges[v][entry.edge_idx].complete;
                let patterns = entry
                    .texts
                    .iter()
                    .map(|t| {
                        if complete {
                            SyllablePattern::complete(t)
                        } else {
                            SyllablePattern::prefix(t)
                        }
                    })
                    .collect();
                graph[v].push(LatticeEdge {
                    to: entry.to,
                    patterns,
                    penalty: entry.penalty,
                    aux: entry.aux,
                });
            }
        }

        let dictionaries = self.all_dictionaries();
        let k = if self.reranks_paths() {
            RESCORE_PATHS.max(want)
        } else {
            want
        };
        let input = SearchInput::new(
            &dictionaries,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |_, _| 0.0,
        )
        .with_aux_codes(&self.aux_codes)
        .with_aux_word_relief(DIRECT_AUX_PENALTY)
        .with_limits(self.search_limits);
        let beam = self.search_limits.beam_width;
        let mut paths = sentence::convert_lattice_paths_detailed(
            &input,
            &graph,
            beam,
            k,
            false,
            &mut self.span_cache.borrow_mut(),
        );
        // 结构均衡代价不视作敲错
        for path in &mut paths {
            path.conversion.penalty = 0.0;
        }
        paths
    }

    /// 确定直接辅码最优切分 `lead_edges` 后，沿该固定音节 + 逐字辅码约束跑标准多前驱 N-best Viterbi：
    /// 接通选词模型字分布（`char_emission`）、整句多路径束搜索（不仅差末词）与同长度神经重排。
    pub(super) fn direct_aux_nbest_conversions(
        &self,
        lead_edges: &[&DirectEdge],
        relax_locked: bool,
        want: usize,
    ) -> Vec<Conversion> {
        let patterns: Vec<SyllablePattern<'_>> = lead_edges
            .iter()
            .map(|e| {
                if e.complete {
                    SyllablePattern::complete(&e.pinyin)
                } else {
                    SyllablePattern::prefix(&e.pinyin)
                }
            })
            .collect();
        let aux_constraints: Vec<Option<&str>> = lead_edges
            .iter()
            .map(|e| {
                if relax_locked && e.locked {
                    None
                } else {
                    e.aux.as_deref()
                }
            })
            .collect();
        let dictionaries = self.all_dictionaries();
        let expanded = self.fuzzy.expand(&patterns);
        let k = if self.reranks_paths() {
            RESCORE_PATHS.max(want)
        } else {
            want
        };
        let table = self.char_table(&patterns);
        let emission = |start: usize, text: &str, syllables: &[String]| {
            table.as_deref().map_or(0.0, |table| {
                char_emission(table, &patterns, start, text, syllables)
            })
        };
        let input = SearchInput::new(
            &dictionaries,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |index, syllable| expanded.cost(index, syllable),
        )
        .with_aux_codes(&self.aux_codes)
        .with_aux_constraints(&aux_constraints)
        .with_emission(&emission)
        .with_limits(self.search_limits);
        let mut paths = sentence::convert_paths(
            &input,
            &expanded.positions(),
            true,
            k,
            &mut self.span_cache.borrow_mut(),
        );
        paths.retain(|p| !p.has_placeholder());
        if paths.len() > 1 && self.reranks_paths() {
            let floor = paths[0].score - self.neural_margin;
            paths.retain(|p| p.score >= floor);
            let pinyin_keys: String = lead_edges.iter().map(|e| e.pinyin.as_str()).collect();
            self.rescore_paths(&mut paths, &pinyin_keys);
        }
        paths
    }

    /// 计算与 `direct_aux_lattice_paths` 同步的 `graph[v][e] -> direct_edges[v][idx]` 索引映射。
    pub(super) fn fuzzy_edge_map(&self, direct_edges: &[Vec<DirectEdge>]) -> Vec<Vec<usize>> {
        direct_edges
            .iter()
            .map(|edges| {
                let mut map = Vec::with_capacity(edges.len() * 2);
                for (edge_idx, edge) in edges.iter().enumerate() {
                    map.push(edge_idx);
                    let pattern = if edge.complete {
                        SyllablePattern::complete(&edge.pinyin)
                    } else {
                        SyllablePattern::prefix(&edge.pinyin)
                    };
                    let expanded = self.fuzzy.expand(&[pattern]);
                    if let Some(alts) = expanded.positions().into_iter().next()
                        && alts.iter().any(|p| p.text != edge.pinyin)
                    {
                        map.push(edge_idx);
                    }
                }
                map
            })
            .collect()
    }

    /// 混输开启时检查全拼整段切分是否比直接辅码更自然（整段切得完且整句分更高）。
    pub(super) fn full_pinyin_beats_direct(&self, keys: &str, direct_score: f64) -> bool {
        let Ok(segs) = parser::segment(keys) else {
            return false;
        };
        let Some(full) = segs
            .into_iter()
            .find(|s| s.syllables.iter().all(|x| x.complete))
        else {
            return false;
        };
        self.convert_sentence(&full.patterns(), true)
            .is_some_and(|conv| !conv.has_placeholder() && conv.score > direct_score)
    }

    /// 按一组逻辑边查词库并逐字核对辅码前缀，按「选择记忆 > 精确辅码长度 > 上下文概率 / 词频」排序。
    pub(super) fn lookup_direct_span(
        &self,
        edges: &[&DirectEdge],
        exact_only: bool,
        log_total: f64,
    ) -> Vec<(Candidate, Option<String>)> {
        let patterns: Vec<SyllablePattern<'_>> = edges
            .iter()
            .map(|e| {
                if e.complete {
                    SyllablePattern::complete(&e.pinyin)
                } else {
                    SyllablePattern::prefix(&e.pinyin)
                }
            })
            .collect();
        let expanded = self.fuzzy.expand(&patterns);
        let positions = expanded.positions();
        let raw_hits = if exact_only {
            self.lookup_exact_all(&positions)
        } else {
            self.lookup_all(&positions)
        };
        let aux_constraints: Vec<Option<&str>> = edges.iter().map(|e| e.aux.as_deref()).collect();
        let has_aux = aux_constraints.iter().any(Option::is_some);
        let single_aux = if edges.len() == 1 {
            edges[0].aux.as_deref()
        } else {
            None
        };

        let mut filtered: Vec<(Match<'_>, Option<String>)> = Vec::new();
        for hit in raw_hits {
            if exact_only && hit.text.chars().count() != edges.len() {
                continue;
            }
            if !exact_only && edges.len() == 1 && hit.text.chars().count() != 1 {
                continue;
            }
            if has_aux {
                if let Some(prefix) = single_aux {
                    let Some(code) = self.matching_code(hit.text, prefix) else {
                        continue;
                    };
                    filtered.push((hit, Some(code.into_owned())));
                } else if self.matches_span_aux(hit.text, &aux_constraints) {
                    filtered.push((hit, None));
                }
            } else {
                filtered.push((hit, None));
            }
        }

        let input_key: String = edges.iter().map(|e| e.pinyin.as_str()).collect();
        let mut ranked: Vec<(u32, bool, f64, Match<'_>, Option<String>)> = filtered
            .into_iter()
            .map(|(hit, code)| {
                let chosen = self.learner.choice_weight(&input_key, hit.text);
                let exact_aux = single_aux
                    .is_some_and(|prefix| code.as_deref().is_some_and(|c| c.len() == prefix.len()));
                let penalty = expanded.penalty(hit.syllables());
                let score = self.word_log_prob(&hit, log_total)
                    + f64::from(self.learner.weight(hit.text)).ln_1p()
                    - penalty
                    - if hit.secondary { 2.0 } else { 0.0 };
                (chosen, exact_aux, score, hit, code)
            })
            .collect();

        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.partial_cmp(&a.2).unwrap_or(Ordering::Equal))
        });

        let mut seen: HashSet<&str> = HashSet::new();
        let mut out = Vec::new();
        for (_, _, _, hit, code) in ranked {
            if !seen.insert(hit.text) {
                continue;
            }
            let display_aux = if self.aux_show {
                code.or_else(|| self.matching_code(hit.text, "").map(Cow::into_owned))
            } else {
                None
            };
            out.push((
                Candidate {
                    text: hit.text.to_owned(),
                    kind: CandidateKind::Chinese,
                    syllables: hit.syllables().map(str::to_owned).collect(),
                    reading: None,
                    translation: None,
                    aux_code: display_aux.clone(),
                    comment: None,
                    misreading: Vec::new(),
                },
                display_aux,
            ));
            if out.len() >= MAX_CANDIDATES {
                break;
            }
        }
        out
    }

    pub(super) fn rank_direct_matches<'a>(
        &self,
        matches: Vec<Match<'a>>,
        input_key: &str,
        aux: Option<&str>,
        log_total: f64,
    ) -> Vec<Match<'a>> {
        let mut scored: Vec<(u32, f64, Match<'a>)> = matches
            .into_iter()
            .filter(|m| aux.is_none_or(|prefix| self.matching_code(m.text, prefix).is_some()))
            .map(|hit| {
                let chosen = self.learner.choice_weight(input_key, hit.text);
                let score = self.word_log_prob(&hit, log_total)
                    + f64::from(self.learner.weight(hit.text)).ln_1p()
                    - if hit.secondary { 2.0 } else { 0.0 };
                (chosen, score, hit)
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal))
        });
        let mut seen = HashSet::new();
        scored
            .into_iter()
            .filter(|(_, _, hit)| seen.insert(hit.text))
            .map(|(_, _, hit)| hit)
            .collect()
    }

    pub(super) fn build_direct_candidate(
        &self,
        hit: &Match<'_>,
        matched_aux: Option<String>,
    ) -> Candidate {
        let aux_code = if self.aux_show {
            matched_aux.or_else(|| self.matching_code(hit.text, "").map(Cow::into_owned))
        } else {
            None
        };
        Candidate {
            text: hit.text.to_owned(),
            kind: CandidateKind::Chinese,
            syllables: hit.syllables().map(str::to_owned).collect(),
            reading: None,
            translation: None,
            aux_code,
            comment: None,
            misreading: Vec::new(),
        }
    }

    pub(super) fn matches_span_aux(&self, word: &str, aux_span: &[Option<&str>]) -> bool {
        let mut chars = word.chars();
        for opt_prefix in aux_span {
            let Some(ch) = chars.next() else {
                return false;
            };
            if let Some(prefix) = opt_prefix {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                if self.matching_code(s, prefix).is_none() {
                    return false;
                }
            }
        }
        chars.next().is_none()
    }

    /// 6 键 `3+3`（如 `ABxCDy`，含 `ABx'CDy`）被强 3 字纯音码（`2+2+2`）在束宽内挤掉时，
    /// 直接查一次精确 `3+3` 双字词库整词，供调用方不挤占首选地补在第 2 位。
    pub(super) fn direct_aux_six_key_word_alt(
        &self,
        direct_edges: &[Vec<DirectEdge>],
        trimmed: &str,
    ) -> Option<Candidate> {
        let first = direct_edges
            .first()?
            .iter()
            .find(|e| e.aux.is_some() && !e.locked && e.to < trimmed.len())?;
        let second = direct_edges
            .get(first.to)?
            .iter()
            .find(|e| e.aux.is_some() && !e.locked && e.to == trimmed.len())?;
        let log_total = (self.total_frequency() as f64).max(1.0).ln();
        self.lookup_direct_span(&[first, second], true, log_total)
            .into_iter()
            .next()
            .map(|(cand, _)| cand)
    }
}

/// 跳过紧跟在音节后的隔音符 `'`。
pub(super) fn skip_apostrophes(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index] == b'\'' {
        index += 1;
    }
    index
}

/// 把 `LatticePath::edges`（词图边索引）映射回 `DirectEdge` 引用序列。
pub(super) fn resolve_path_edges<'a>(
    direct_edges: &'a [Vec<DirectEdge>],
    path: &LatticePath,
    map: Vec<Vec<usize>>,
) -> Vec<&'a DirectEdge> {
    path.edges
        .iter()
        .filter_map(|&(from, lat_idx)| {
            let direct_idx = *map.get(from)?.get(lat_idx)?;
            direct_edges.get(from)?.get(direct_idx)
        })
        .collect()
}

/// 独立聚拢锁字无命中（如 `nirx/` 且无任何字匹配）时构造展示用的切分与 `[rx]` 辅码段，让用户看清自己敲了什么。
pub(super) fn locked_miss_display(
    trimmed: &str,
    layout: &Layout,
    fuzzy: &crate::fuzzy::FuzzyRules,
    gather_key: char,
) -> (Option<Segmentation>, Vec<Option<String>>, String) {
    let bytes = trimmed.as_bytes();
    let gather = gather_key as u8;
    if bytes.len() >= 5
        && bytes[4] == gather
        && let Some(pinyin) = layout.pair(bytes[0] as char, bytes[1] as char, fuzzy)
    {
        let aux = trimmed[2..4].to_owned();
        let rest_tail = trimmed[skip_apostrophes(bytes, 5)..].to_owned();
        return (
            Some(Segmentation {
                syllables: vec![Syllable::complete(&pinyin)],
            }),
            vec![Some(aux)],
            rest_tail,
        );
    }
    (None, Vec::new(), trimmed.to_owned())
}

/// 按直接辅码路径的边跨度，把 `keys` 按音节（含附着辅码）用 `'` 分隔开（`nirhc` → `nir'hc`）。
/// `offset` 是开头 `'` 的个数，边的位置从它之后算起；路径没盖到的键跟在最后。
pub(super) fn raw_keys_for_edges(keys: &str, offset: usize, edges: &[&DirectEdge]) -> String {
    let (leading, trimmed) = keys.split_at(offset);
    let mut out = String::with_capacity(keys.len() + edges.len());
    out.push_str(leading);
    let mut from = 0;
    for to in edges.iter().map(|edge| edge.to).chain([trimmed.len()]) {
        let chunk = &trimmed[from..to];
        // 敲过的 `'` 已经算在前一个音节的跨度里，不再补
        if from > 0 && !chunk.is_empty() && !out.ends_with('\'') {
            out.push('\'');
        }
        out.push_str(chunk);
        from = to;
    }
    out
}
