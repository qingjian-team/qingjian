//! 上屏的词记进学习：转移、推进上下文链、自动造词，以及判断词是否已知。

use qingjian_dictionary::Dictionary;

use super::Transition;
use crate::candidate::{Candidate, CandidateKind};
use crate::engine::learning::Learner;
use crate::engine::{
    AUTO_WORD_MAX_CHARS, AUTO_WORD_THRESHOLD, AUTO_WORD_THRESHOLD_SAME_BUFFER,
    EXPLICIT_TRANSITION_WEIGHT, Engine,
};

impl Engine {
    /// 一个中文词上屏了：记 `times` 份转移、推进链；`auto_word` 为真（用户自己选的词）时，
    /// 紧接着上一个词、合起来词库里没有、且这条接续记够次数还自动造词。
    pub(in crate::engine) fn record_word(
        &mut self,
        text: &str,
        syllables: &[String],
        times: u32,
        auto_word: bool,
        buffer_left: bool,
    ) {
        self.learner
            .record_transition(self.chain.context(), text, times);
        self.recording
            .push(Transition::new(self.chain.context(), text, times));
        if auto_word {
            let same_buffer = self.chain.same_buffer();
            let threshold = if same_buffer {
                AUTO_WORD_THRESHOLD_SAME_BUFFER
            } else {
                AUTO_WORD_THRESHOLD
            };
            self.try_auto_word(text, syllables, threshold, !same_buffer);
        }
        self.chain.advance(text, syllables, buffer_left);
    }

    /// 上一个词 + 这个词合成用户词的条件见 [`AUTO_WORD_THRESHOLD`]；`auto` 区分跨段系统自动造词与同段手动拼词。
    pub(in crate::engine) fn try_auto_word(
        &mut self,
        text: &str,
        syllables: &[String],
        threshold: u32,
        auto: bool,
    ) {
        let Some(previous) = self.chain.previous().map(str::to_owned) else {
            return;
        };
        // 同一个词连打几遍（试输入、强调）不是在造新词：屎山 + 屎山 不合成 屎山屎山
        if previous == text {
            return;
        }
        let joined = format!("{previous}{text}");
        let chars = joined.chars().count();
        let mut joined_syllables = self.chain.previous_syllables().to_vec();
        joined_syllables.extend(syllables.iter().cloned());
        if chars > AUTO_WORD_MAX_CHARS || chars != joined_syllables.len() {
            return;
        }
        // 这条转移刚记过，计数已含本次；阈值按「选了几次」算，计数是按份记的
        let seen = self
            .learner
            .user_ngram()
            .map_or(0, |b| b.pair(Some(&previous), text));
        if seen < threshold * EXPLICIT_TRANSITION_WEIGHT {
            return;
        }
        let candidate = Candidate {
            text: joined,
            kind: CandidateKind::Chinese,
            syllables: joined_syllables,
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        };
        if self.knows_word(&candidate) {
            return;
        }
        tracing::debug!(text = %candidate.text, auto, "learned auto user word from transition");
        if auto {
            self.learner
                .learn_auto_word(&candidate.text, &candidate.syllables);
        } else {
            self.learner
                .learn_word(&candidate.text, &candidate.syllables);
        }
        self.learner.record(&candidate);
    }

    /// 用户词（自造词、接受过的云端词）里有这个词（同音节）。
    pub(in crate::engine) fn is_user_word(&self, candidate: &Candidate) -> bool {
        let patterns: Vec<_> = candidate
            .syllables
            .iter()
            .map(|s| qingjian_dictionary::SyllablePattern::complete(s))
            .collect();
        !patterns.is_empty()
            && self.learner.user_words().is_some_and(|words| {
                words
                    .lookup_exact(&patterns)
                    .iter()
                    .any(|hit| hit.text == candidate.text)
            })
    }

    /// 给定文本是否是用户词（按当前作用域或任意用户词条匹配，用于跳过首位用户词时触发隐式衰减）。
    pub(in crate::engine) fn is_user_word_text(&self, text: &str) -> bool {
        self.learner.has_user_word(text)
    }

    /// 主词库、用户词或已启用的自定义短语里是否已有这个词（同音节 / 同编码）。
    ///
    /// 置顶候选产生的自定义短语编码是作用域原文（全拼拼串或双拼键串），造词前一起判重，
    /// 避免同一个词在自定义短语与用户词表里各记一份（#1038）。
    pub(in crate::engine) fn knows_word(&self, candidate: &Candidate) -> bool {
        let syllables: Vec<&str> = candidate.syllables.iter().map(String::as_str).collect();
        if syllables.is_empty() {
            return true;
        }
        let known = |dictionary: &Dictionary| {
            dictionary
                .lookup(&syllables, false)
                .iter()
                .any(|hit| hit.exact && hit.text == candidate.text)
        };
        if self.all_dictionaries().into_iter().any(known) {
            return true;
        }
        let full_code = syllables.concat();
        self.custom_phrases_by_text
            .get(&candidate.text)
            .is_some_and(|indices| {
                indices.iter().any(|&idx| {
                    let Some(phrase) = self.custom_phrases.get(idx) else {
                        return false;
                    };
                    if phrase.code == full_code {
                        return true;
                    }
                    self.shuangpin.as_deref().is_some_and(|layout| {
                        let decoded = layout.decode_fuzzy(&phrase.code, &self.fuzzy);
                        decoded.is_complete()
                            && decoded.pinyin().split('\'').eq(syllables.iter().copied())
                    })
                })
            })
    }
}
