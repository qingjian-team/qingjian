//! 笔画输入法查询与消费：单字精确/前缀/通配/容错、分隔符多字词组连打、高频部首补全。

use std::collections::HashSet;
use std::time::{Duration, Instant};

use qingjian_dictionary::SyllablePattern;

use crate::chaizi::StrokeHit;
use crate::engine::{Learner, MAX_CANDIDATES};
use crate::{Candidate, CandidateKind, CandidateList, Engine, Query, Timings, sentence, stroke};

/// 单字笔画初筛上限（按字频与上下文重排后再截断到 `MAX_CANDIDATES`）。
const SINGLE_POOL: usize = 160;

/// 多字笔画词组连打时，首段取多少个高频字展开读音去流式查词库。
const MULTI_FIRST_CHARS: usize = 24;

/// 多字词组流式查词库时最多展开多少个去重首音节（控制手机上的查询耗时）。
const MULTI_FIRST_SYLLABLES: usize = 32;

/// 词组候选中最多展示多少条多字词（其余名额留给首段单字，方便分次选字）。
const MULTI_WORD_LIMIT: usize = 24;

impl Engine {
    /// 笔画模式查询。
    pub(super) fn query_stroke(&self, keys: &str, rest: String, start: Instant) -> Query {
        if !keys.chars().all(stroke::is_stroke_key) {
            return self.query_raw(keys, rest, start);
        }
        let segments: Vec<&str> = keys.split('\'').filter(|seg| !seg.is_empty()).collect();
        if segments.is_empty() {
            return self.query_raw(keys, rest, start);
        }
        let parse = start.elapsed();

        let lookup_start = Instant::now();
        let trailing_sep = keys.ends_with('\'');
        let radicals: Vec<String> = if trailing_sep {
            Vec::new()
        } else {
            stroke::radicals_for(segments.last().copied().unwrap_or_default())
                .into_iter()
                .map(str::to_owned)
                .collect()
        };

        let mut items: Vec<Candidate> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        if segments.len() >= 2 {
            let words = self.stroke_multi_words(keys, &segments);
            for candidate in words.into_iter().take(MULTI_WORD_LIMIT) {
                if seen.insert(candidate.text.clone()) {
                    items.push(candidate);
                }
            }
        }

        let single_seg = segments[0];
        let single_candidates = self.stroke_single_chars(single_seg);
        for candidate in single_candidates {
            if items.len() >= MAX_CANDIDATES {
                break;
            }
            if seen.insert(candidate.text.clone()) {
                items.push(candidate);
            }
        }

        let lookup = lookup_start.elapsed();

        Query {
            segmentations: Vec::new(),
            spelled: 0,
            candidates: CandidateList { items },
            tail: String::new(),
            text: self.composition.typed_text(),
            cursor: self.composition.cursor(),
            rest,
            timings: Timings {
                parse,
                lookup,
                rank: Duration::ZERO,
            },
            correction: None,
            decoded_keys: true,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            raw_display: None,
            typed_display: Some(stroke::format_preedit(keys)),
            typed_case: None,
            pinyin_choices: radicals,
            aux: None,
            syllable_aux: Vec::new(),
            held: String::new(),
        }
    }

    /// 单字笔画候选：用户显式选择优先，其次整字打全（`一`、`二`、`工`），再按字频 + 上下文排前缀与容错。
    fn stroke_single_chars(&self, segment: &str) -> Vec<Candidate> {
        let Some(table) = self.char_tables.get() else {
            return Vec::new();
        };
        let hits = table.lookup_stroke_chars(segment, SINGLE_POOL);
        if hits.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(u32, bool, bool, f64, StrokeHit)> = hits
            .into_iter()
            .map(|hit| {
                let mut buf = [0u8; 4];
                let text = hit.ch.encode_utf8(&mut buf);
                let choice = self.learner.choice_weight(segment, text);
                let user_weight = self.learner.weight(text);
                let rank_term = -((hit.rank as f64 + 1.0).ln());
                let lm_lp = sentence::transition_log_prob(
                    &*self.language_model,
                    self.personal(),
                    self.chain.context(),
                    text,
                    rank_term,
                );
                let user_term = (user_weight as f64 + 1.0).ln();
                // 没打全的字更靠字频：同一个前缀下字多，冷僻字不该因上文被顶上来
                let score = if hit.exact {
                    rank_term * 0.9 + lm_lp * 0.45 + user_term * 0.6
                } else {
                    rank_term * 1.45 + lm_lp * 0.45 + user_term * 0.65
                };
                (choice, hit.exact, !hit.fuzzy, score, hit)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| b.3.total_cmp(&a.3))
                .then_with(|| a.4.rank.cmp(&b.4.rank))
        });

        scored
            .into_iter()
            .take(MAX_CANDIDATES)
            .map(|(_, _, _, _, hit)| {
                let syllables = if !hit.reading.is_empty()
                    && hit.reading.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    vec![hit.reading.to_owned()]
                } else {
                    Vec::new()
                };
                Candidate {
                    text: hit.ch.to_string(),
                    kind: CandidateKind::Chinese,
                    syllables,
                    reading: None,
                    translation: None,
                    aux_code: None,
                    comment: None,
                    misreading: Vec::new(),
                }
            })
            .collect()
    }

    /// 分隔符多字笔画词组查询（如 `szhs'szh` →「中国」）：
    /// 零额外内存索引——由首段高频字的读音流式扫描词库 + 语言模型接续，逐字核验笔顺前缀。
    fn stroke_multi_words(&self, full_keys: &str, segments: &[&str]) -> Vec<Candidate> {
        let Some(table) = self.char_tables.get() else {
            return Vec::new();
        };
        let first_hits = table.lookup_stroke_chars(segments[0], MULTI_FIRST_CHARS);
        if first_hits.is_empty() {
            return Vec::new();
        }
        let target_len = segments.len();
        let mut first_syllables: Vec<&str> = Vec::new();
        for hit in &first_hits {
            for reading in hit.all_readings.split(' ') {
                if reading.is_empty() || !reading.bytes().all(|b| b.is_ascii_alphabetic()) {
                    continue;
                }
                if !first_syllables.contains(&reading) {
                    first_syllables.push(reading);
                    if first_syllables.len() >= MULTI_FIRST_SYLLABLES {
                        break;
                    }
                }
            }
            if first_syllables.len() >= MULTI_FIRST_SYLLABLES {
                break;
            }
        }

        let mut collected: Vec<(String, Vec<String>, u32, bool)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        let matches_all_segments = |word: &str| -> Option<bool> {
            if word.chars().count() != target_len {
                return None;
            }
            let mut all_exact = true;
            for (ch, seg) in word.chars().zip(segments) {
                let seq = table.strokes_of(ch)?;
                if !stroke::matches_prefix(seq, seg) {
                    return None;
                }
                if seq.len() != seg.len() {
                    all_exact = false;
                }
            }
            Some(all_exact)
        };

        if !first_syllables.is_empty() {
            let patterns: Vec<SyllablePattern<'_>> = first_syllables
                .iter()
                .map(|s| SyllablePattern::complete(s))
                .collect();
            let positions = [patterns.as_slice()];
            let mut collect_dict = |dict: &qingjian_dictionary::Dictionary| {
                dict.visit_pattern_alt(&positions, |hit| {
                    if let Some(all_exact) = matches_all_segments(hit.text)
                        && seen.insert(hit.text.to_owned())
                    {
                        collected.push((
                            hit.text.to_owned(),
                            hit.syllables().map(str::to_owned).collect(),
                            hit.frequency,
                            all_exact,
                        ));
                    }
                });
            };
            for dict in self.all_dictionaries() {
                collect_dict(dict);
            }
            if let Some(user_dict) = self.learner.user_words() {
                collect_dict(user_dict);
            }
        }

        // 两字词额外补语言模型二元接续（词库未收但极常见的双字搭配）
        if target_len == 2 {
            for hit in first_hits.iter().take(8) {
                let mut buf = [0u8; 4];
                let head = hit.ch.encode_utf8(&mut buf);
                if let Some(ngram) = self.learner.user_ngram() {
                    for (next, _) in ngram.successors(head).into_iter().take(16) {
                        if next.chars().count() == 1
                            && let Some(ch2) = next.chars().next()
                            && let Some(seq2) = table.strokes_of(ch2)
                            && stroke::matches_prefix(seq2, segments[1])
                        {
                            let word = format!("{head}{next}");
                            if seen.insert(word.clone()) {
                                let all_exact = hit.exact && seq2.len() == segments[1].len();
                                collected.push((word, Vec::new(), 500, all_exact));
                            }
                        }
                    }
                }
                for (next, _) in self.language_model.successors(head, 24) {
                    if next.chars().count() == 1
                        && let Some(ch2) = next.chars().next()
                        && let Some(seq2) = table.strokes_of(ch2)
                        && stroke::matches_prefix(seq2, segments[1])
                    {
                        let word = format!("{head}{next}");
                        if seen.insert(word.clone()) {
                            let all_exact = hit.exact && seq2.len() == segments[1].len();
                            collected.push((word, Vec::new(), 100, all_exact));
                        }
                    }
                }
            }
        }

        let log_total = (self.dictionary.total_frequency() as f64).max(1.0).ln();
        let mut scored: Vec<(u32, bool, f64, String, Vec<String>)> = collected
            .into_iter()
            .map(|(word, syllables, freq, all_exact)| {
                let choice = self.learner.choice_weight(full_keys, &word);
                let user_w = self.learner.weight(&word);
                let fallback = sentence::fallback_log_prob(&word, freq, false, log_total);
                let lm_lp = sentence::transition_log_prob(
                    &*self.language_model,
                    self.personal(),
                    self.chain.context(),
                    &word,
                    fallback,
                );
                let score = lm_lp + (user_w as f64 + 1.0).ln() * 0.6;
                (choice, all_exact, score, word, syllables)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.total_cmp(&a.2))
        });

        scored
            .into_iter()
            .map(|(_, _, _, text, syllables)| Candidate {
                text,
                kind: CandidateKind::Chinese,
                syllables,
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: Vec::new(),
            })
            .collect()
    }

    /// 笔画模式候选上屏消费的缓冲区字节数与学习键：
    /// 按候选字数消费等量的 `'` 分隔段及紧随分隔符，多字连打选单字时剩余段留在缓冲区。
    pub(in crate::engine) fn stroke_consumed(&self, candidate: &Candidate) -> (usize, String) {
        let keys = self.composition.scope();
        let want_segments = candidate.text.chars().count().max(1);
        let mut consumed = 0usize;
        let mut segs_seen = 0usize;
        let mut in_seg = false;
        for (idx, ch) in keys.char_indices() {
            if ch == '\'' {
                if in_seg {
                    segs_seen += 1;
                    in_seg = false;
                    if segs_seen >= want_segments {
                        // 把紧随本段的分隔符一并吃掉
                        let mut end = idx + ch.len_utf8();
                        while keys[end..].starts_with('\'') {
                            end += 1;
                        }
                        consumed = end;
                        break;
                    }
                }
            } else {
                in_seg = true;
            }
            consumed = idx + ch.len_utf8();
        }
        if segs_seen < want_segments && in_seg {
            consumed = keys.len();
        }
        let learn_key = keys[..consumed].trim_matches('\'').to_owned();
        (consumed, learn_key)
    }

    /// 笔画模式左侧栏点选高频部首：将光标前当前字的笔顺段替换为该部首的标准起手笔顺。
    pub fn apply_stroke_radical(&mut self, label: &str) -> bool {
        if !self.stroke || self.english_mode || self.composition.is_empty() {
            return false;
        }
        let Some(strokes) = stroke::radical_strokes(label) else {
            return false;
        };
        let cursor = self.composition.cursor();
        let before = &self.composition.text()[..cursor];
        let seg_start = before.rfind('\'').map_or(0, |idx| idx + 1);
        let seg_len = cursor - seg_start;
        if seg_len == 0 {
            return false;
        }
        self.composition.delete_before_cursor(seg_len);
        for ch in strokes.chars() {
            self.composition.push(ch);
        }
        self.forget_span_cache();
        true
    }
}
