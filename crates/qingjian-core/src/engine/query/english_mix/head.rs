//! 「英文头 + 拼音尾」的中英混输：`firefoxliulanqi` → Firefox浏览器，切分、与整段拼音读法比分、出候选。

use std::time::{Duration, Instant};

use crate::engine::decoded::raw_keys;
use crate::engine::query::english_mix::{
    english_log_prob, is_two_letter_acronym, personal_english_bonus, plain_partial_omission_penalty,
};
use crate::engine::{
    ENGLISH_SWITCH_PENALTY, Learner, MIN_COMPLETION_LETTERS, MIN_ENGLISH_TAIL_HEAD_LETTERS,
    MIN_ENGLISH_TAIL_LETTERS, MIN_PINYIN_LIKE_TAIL_LETTERS,
};
use crate::english::adapt_mixed_case;
use crate::sentence::Conversion;
use crate::{
    Candidate, CandidateKind, CandidateList, Engine, Query, Segmentation, Timings, correction,
    parser,
};

/// 「英文头 + 拼音尾」的切法：`firefoxliulanqi` 切成头 Firefox 与尾 `liulanqi`。
/// 见 [`Engine::split_english_head`]。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EnglishHead {
    /// 头段（英文）占作用域开头多少字节。
    pub head_len: usize,

    /// 头段对应的英文词，按词表里的写法（`firefox` → Firefox、`wifi` → WiFi）。
    pub word: String,

    /// 整段字母也能读成拼音：两种读法要比分（[`Engine::mixed_head_beats_plain`]）。
    pub competes: bool,

    /// 个人英文词表里的使用次数加成（nat），比分时叠在 `log_prob` 上。
    pub(in crate::engine) personal_bonus: f64,

    /// 这个英文词的静态 log 概率（按随包词表词频估），比分用。
    pub log_prob: f64,
}

impl Engine {
    /// 整段输入的开头是不是一个英文词、后接完整拼音：`firefoxliulanqi` → Firefox + 浏览器，
    /// 双拼同理（`githubvhhc` → GitHub + 账号）。与 [`Self::split_english_tail`] 对称。
    pub(crate) fn split_english_head(&self, scope: &str) -> Option<EnglishHead> {
        if !self.english_in_chinese
            || self.zhuyin
            || scope.len() < MIN_ENGLISH_TAIL_LETTERS + MIN_ENGLISH_TAIL_HEAD_LETTERS
        {
            return None;
        }
        let shuangpin = self.shuangpin.as_deref();
        let valid_chars = match shuangpin {
            Some(layout) => scope.chars().all(|c| layout.is_key(c)),
            None => scope.bytes().all(|b| b.is_ascii_lowercase()),
        };
        if !valid_chars {
            return None;
        }
        let lists = self.english_lists();
        if lists.is_empty() {
            return None;
        }
        if self
            .english
            .as_ref()
            .is_some_and(|words| words.get(scope).is_some())
        {
            return None;
        }
        let (competes, unlikely) = if shuangpin.is_some() {
            let complete = self.shuangpin_mixed_is_complete(scope);
            (complete, !complete)
        } else {
            let full = self.segment(scope).ok();
            let unlikely = full.is_none()
                || correction::unlikely_pinyin(full.as_ref().and_then(|s| s.first()), "")
                || correction::trailing_single_letter(full.as_ref().and_then(|s| s.first()));
            (full.is_some(), unlikely)
        };
        if unlikely {
            if shuangpin.is_none() && self.active_correction(scope).is_some() {
                return None;
            }
            if scope.len() >= MIN_COMPLETION_LETTERS
                && lists
                    .iter()
                    .any(|words| !words.complete(scope, 1).is_empty())
            {
                return None;
            }
        }
        let personal = self.learner.user_english();
        let longest = scope.len() - MIN_ENGLISH_TAIL_HEAD_LETTERS;
        (MIN_ENGLISH_TAIL_LETTERS..=longest)
            .rev()
            .find_map(|head_len| {
                let head = &scope[..head_len];
                if !head.bytes().all(|b| b.is_ascii_lowercase()) {
                    return None;
                }
                let words = lists.iter().find(|words| words.get(head).is_some())?;
                let word = words.get(head)?;
                let known = personal.is_some_and(|words| words.get(head).is_some());
                if head_len == MIN_ENGLISH_TAIL_LETTERS
                    && !is_two_letter_acronym(head, Some(word))
                    && !known
                {
                    return None;
                }
                if shuangpin.is_some()
                    && unlikely
                    && head_len < MIN_PINYIN_LIKE_TAIL_LETTERS
                    && self.active_correction(scope).is_some()
                {
                    return None;
                }
                let head_is_pinyin = match shuangpin {
                    Some(layout) => {
                        layout.decode_fuzzy(head, &self.fuzzy).is_complete()
                            || (self.shuangpin_full_pinyin && parser::is_fully_segmentable(head))
                    }
                    None => parser::is_fully_segmentable(head),
                };
                // 开头本身能读成拼音的不切（`changju` 的 chang、`sizeyunsuan` 的 size、`qingjiansurufa` 的 qingjian）：
                // 那是在打拼音，切成英文会把词级候选整个换掉；只认拼音读不通的英文词（firefox、github、wifi）
                if head_is_pinyin {
                    return None;
                }
                let tail = &scope[head_len..];
                let tail_valid = if shuangpin.is_some() {
                    self.shuangpin_mixed_is_complete(tail)
                } else {
                    self.is_fully_segmentable(tail)
                };
                if !tail_valid {
                    return None;
                }
                let bundled_freq = self
                    .english
                    .as_ref()
                    .and_then(|words| words.frequency(head));
                let personal_uses = personal.and_then(|words| words.frequency(head));
                Some(EnglishHead {
                    head_len,
                    word: word.to_owned(),
                    competes,
                    personal_bonus: personal_english_bonus(personal_uses),
                    log_prob: english_log_prob(bundled_freq),
                })
            })
    }

    /// 整段也能读成拼音时，「英文头 + 拼音尾」与整段按拼音读比分（对称于 [`Self::compare_mixed_tail`]）。
    pub(in crate::engine::query) fn mixed_head_beats_plain(
        &self,
        scope: &str,
        head: &EnglishHead,
    ) -> bool {
        let Some(plain_segmentations) = self.segment_for_english_tail(scope) else {
            return false;
        };
        if self.has_chosen_plain_word(scope, &plain_segmentations) {
            return false;
        }
        let convert_from = |segmentations: &[Segmentation], whole: bool| {
            let (best, conversion) = self.best_static_conversion(segmentations, whole)?;
            let abbr_penalty = if self.shuangpin.is_none() {
                plain_partial_omission_penalty(best, None)
            } else {
                0.0
            };
            Some((conversion, abbr_penalty))
        };
        let Some(tail_segmentations) = self.segment_for_english_tail(&scope[head.head_len..])
        else {
            return false;
        };
        let (Some((tail, _)), Some((plain, abbr_penalty))) = (
            convert_from(&tail_segmentations, false),
            convert_from(&plain_segmentations, true),
        ) else {
            return false;
        };
        if tail.has_placeholder() {
            return false;
        }
        let comparable = |c: &Conversion| c.static_score - c.penalty;
        let mixed =
            head.log_prob + head.personal_bonus + comparable(&tail) - ENGLISH_SWITCH_PENALTY;
        let plain_score = comparable(&plain) - abbr_penalty;
        tracing::debug!(
            word = %head.word,
            tail = %tail.text, tail = comparable(&tail),
            plain = %plain.text, plain = plain_score, abbr_penalty,
            head_log_prob = head.log_prob, mixed,
            wins = mixed > plain_score,
            "mixed head vs plain score"
        );
        mixed > plain_score
    }

    /// 英文头加上尾段拼音转成的汉字：候选音节为英文头原字母加上尾段各全拼音节。
    pub(in crate::engine::query) fn mixed_head_sentence(
        &self,
        head: &EnglishHead,
        tail_seg: &Segmentation,
        typos: bool,
    ) -> Option<Candidate> {
        let conversion = self.convert_sentence_guarded(tail_seg, typos, false)?;
        if conversion.has_placeholder() {
            return None;
        }
        let typed_head = &self.composition.scope()[..head.head_len];
        let word = if self.shuangpin.is_none() && self.composition.has_shifted() {
            let typed_scope = self.composition.typed_scope();
            typed_scope.get(..head.head_len).map_or_else(
                || head.word.clone(),
                |raw| adapt_mixed_case(&head.word, raw),
            )
        } else {
            head.word.clone()
        };
        let mut syllables = Vec::with_capacity(1 + conversion.syllables.len());
        syllables.push(typed_head.to_owned());
        syllables.extend(conversion.syllables);
        Some(Candidate {
            text: format!("{}{}", word, conversion.text),
            kind: CandidateKind::Sentence,
            syllables,
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        })
    }

    /// 「英文头 + 拼音尾」查询（`firefoxliulanqi` → Firefox浏览器）：
    /// 首位为混合整句（吃掉整段），整段也能读成拼音时第 2 位兜底放纯拼音首选，
    /// 其后附带英文头本身（让用户可只先上屏英文头、留拼音尾继续选）。
    pub(in crate::engine::query) fn query_english_head(
        &self,
        keys: &str,
        head: &EnglishHead,
        rest: &str,
        start: Instant,
    ) -> Option<Query> {
        let tail_keys = &keys[head.head_len..];
        let tail_segs = self.segment_for_english_tail(tail_keys)?;
        let tail_best = self.sentence_segmentation(&tail_segs, true)?;
        let mixed = self.mixed_head_sentence(head, tail_best, true)?;
        let parse = start.elapsed();

        let rank_start = Instant::now();
        let mut items = vec![mixed];
        // 整段也能读成拼音时把纯拼音兜底放第 2 位，防止误切时找不到原中文
        if head.competes
            && let Some(full_segs) = self.segment_for_english_tail(keys)
            && let Some(full_best) = self.sentence_segmentation(&full_segs, true)
            && let Some(plain) = self
                .sentence_paths(&full_best.patterns(), false, false, 1)
                .into_iter()
                .next()
                .filter(|c| !c.has_placeholder())
            && !items.iter().any(|item| item.text == plain.text)
        {
            items.push(Candidate {
                kind: if plain.word_count() >= 2 {
                    CandidateKind::Sentence
                } else {
                    CandidateKind::Chinese
                },
                text: plain.text,
                syllables: plain.syllables,
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: Vec::new(),
            });
        }
        // 附带英文头本身：选它只吃掉英文头，剩余拼音留在缓冲区继续组句
        let display_head = if self.shuangpin.is_none() && self.composition.has_shifted() {
            let typed_scope = self.composition.typed_scope();
            typed_scope.get(..head.head_len).map_or_else(
                || head.word.clone(),
                |raw| adapt_mixed_case(&head.word, raw),
            )
        } else {
            head.word.clone()
        };
        if !items.iter().any(|item| item.text == display_head) {
            items.push(self.english_candidate(&display_head));
        }
        self.insert_shortcuts(&mut items, keys);
        self.insert_emoji(&mut items);
        self.insert_keyword_shortcuts(&mut items);
        let rank = rank_start.elapsed();

        let tail_decoded = self.best_decoded(tail_keys);
        let tail_display = if let Some(decoded) = tail_decoded.as_ref() {
            decoded.marked()
        } else {
            tail_best.spelled()
        };
        let typed_display = Some(format!("{}'{tail_display}", &keys[..head.head_len]));
        let raw_display = self.shuangpin_raw_display(items.first(), || {
            let (tail, pending) = raw_keys(tail_decoded.as_ref(), tail_keys);
            (format!("{}'{tail}", &keys[..head.head_len]), pending)
        });
        Some(Query {
            segmentations: Vec::new(),
            spelled: 0,
            candidates: CandidateList { items },
            tail: String::new(),
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest: rest.to_owned(),
            decoded_keys: self.shuangpin.is_some() || self.zhuyin,
            shuangpin_raw_preedit: self.shuangpin.is_some() && self.shuangpin_raw_preedit,
            shuangpin_raw_window: self.shuangpin.is_some() && self.shuangpin_raw_window,
            raw_display,
            typed_display,
            typed_case: None,
            pinyin_choices: Vec::new(),
            correction: None,
            aux: self.aux_segment(),
            syllable_aux: Vec::new(),
            held: String::new(),
            timings: Timings {
                parse,
                lookup: Duration::ZERO,
                rank,
            },
        })
    }
}
