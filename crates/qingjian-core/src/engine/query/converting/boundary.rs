//! 全拼完整输入的跨音节换位备选。

use qingjian_dictionary::SyllablePattern;

use crate::correction::{self, typo};
use crate::engine::Learner;
use crate::sentence::{Conversion, SentenceWord};
use crate::{Engine, parser};

/// 扣过换位代价后，还须领先原样路径的分差（nat）。
const BOUNDARY_TRANSPOSE_MARGIN: f64 = 2.0;

impl Engine {
    pub(super) fn boundary_transpose(
        &self,
        scope: &str,
        patterns: &[SyllablePattern<'_>],
        raw: &Conversion,
    ) -> Option<Conversion> {
        if !self.spelling_correction
            || self.zhuyin
            || self.nine_key
            || raw.word_count() <= 1
            || raw.altered()
            || raw.has_placeholder()
            || self
                .code
                .as_ref()
                .is_some_and(|code| !self.phonetic || scope.len() <= code.code_length)
            || !correction::eligible(scope)
        {
            return None;
        }

        let mut weak = raw
            .words
            .iter()
            .flat_map(|word| std::iter::repeat_n(self.is_weak_word(word), word.syllables.len()));
        let mut previous_weak = weak.next()?;
        let mut best = None;
        let mut best_score = raw.score + BOUNDARY_TRANSPOSE_MARGIN;
        // 只检查弱位相邻的边界。mai|na 的 n 归到前一个音节，修为 mian|a；
        // 邻接的两个音节之外沿用原切分，不为每个变体重跑切分器。
        for (index, (pair, next_weak)) in patterns.windows(2).zip(weak).enumerate() {
            let at_weak_boundary = previous_weak || next_weak;
            previous_weak = next_weak;
            if !at_weak_boundary {
                continue;
            }
            let (left, right) = (pair[0].text, pair[1].text);
            let Some((right_first, right_rest)) = right.split_at_checked(1) else {
                continue;
            };
            if !parser::is_syllable(right_rest) {
                continue;
            }
            let typed = [left, right_first].concat();
            for swap in typed.len().saturating_sub(3)..typed.len() - 1 {
                let mut repaired = typed.as_bytes().to_vec();
                repaired.swap(swap, swap + 1);
                let Ok(repaired) = str::from_utf8(&repaired) else {
                    continue;
                };
                if !typo::is_boundary_transpose(&typed, repaired) {
                    continue;
                }
                let mut corrected = patterns.to_vec();
                corrected[index] = SyllablePattern::complete(repaired);
                corrected[index + 1] = SyllablePattern::complete(right_rest);
                let Some(path) = self.convert_sentence(&corrected, false) else {
                    continue;
                };
                let accepted = self.learner.typo_count(&typed, repaired);
                let score = path.score - self.typo_costs.correction_cost(true, accepted);
                if score > best_score
                    && !path.altered()
                    && !path.has_placeholder()
                    && word_covers_repair(&path, index)
                {
                    best_score = score;
                    best = Some(path);
                }
            }
        }
        best.filter(|_| self.learner.raw_count(scope) == 0)
    }

    pub(super) fn is_weak_word(&self, word: &SentenceWord) -> bool {
        word.text.chars().count() == 1
            || (!self.language_model.is_empty()
                && self.language_model.log_prob(None, &word.text).is_none())
    }
}

/// 修过的音节要落在词里，免得换位只拿另一个高频单字投机。
fn word_covers_repair(path: &Conversion, index: usize) -> bool {
    path.words
        .iter()
        .flat_map(|word| std::iter::repeat_n(word, word.syllables.len()))
        .nth(index)
        .is_some_and(|word| word.syllables.len() >= 2)
}
