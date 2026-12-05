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
            let threshold = if self.chain.same_buffer() {
                AUTO_WORD_THRESHOLD_SAME_BUFFER
            } else {
                AUTO_WORD_THRESHOLD
            };
            self.try_auto_word(text, syllables, threshold);
        }
        self.chain.advance(text, syllables, buffer_left);
    }

    /// 上一个词 + 这个词合成用户词的条件见 [`AUTO_WORD_THRESHOLD`]。
    pub(in crate::engine) fn try_auto_word(
        &mut self,
        text: &str,
        syllables: &[String],
        threshold: u32,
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
        };
        if self.knows_word(&candidate) {
            return;
        }
        if self.has_pinned_phrase(&candidate.syllables.concat(), &candidate.text) {
            return;
        }
        tracing::debug!(text = %candidate.text, "自动造词");
        self.learner
            .learn_word(&candidate.text, &candidate.syllables);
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

    /// 自定义短语里是否已有同码同词（`[general] custom_phrases`，简体存）。有就别再造用户词：
    /// 短语会把这个码下的候选整个挡掉，用户词只会在短语被删掉后冒出来，两处各记一份删不干净（#1038）。
    pub(in crate::engine) fn has_pinned_phrase(&self, code: &str, text: &str) -> bool {
        let text = self
            .traditional
            .restore(text)
            .unwrap_or_else(|| text.to_owned());
        self.custom_phrases
            .iter()
            .any(|phrase| phrase.enabled && phrase.code == code && phrase.text == text)
    }

    /// 主词库或用户词里是否已有这个词（同音节）。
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
        self.all_dictionaries().into_iter().any(known)
    }
}
