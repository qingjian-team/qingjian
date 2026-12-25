//! 选词模型带整句解码器时，把解码器出的整句并进词图的整句里，一起交给选词重排。

use qingjian_dictionary::SyllablePattern;

use crate::engine::keys::matches_patterns;
use crate::engine::{ALTERNATE_MIN_SYLLABLES, CHOICE_SENTENCE_CANDIDATES};
use crate::{Candidate, CandidateKind, Engine, Segmentation};

impl Engine {
    /// 词图的整句 `lattice` 里交错并进解码器的整句，词图首选留在第一（它带着个人学习与用户词）。
    /// 解码器只认敲的读音，这几种输入只用词图：后面还有英文尾巴、末音节没打完、词图按敲错边读通的、敲了声调的，
    /// 还有词图已判定用不着整句的短输入。
    pub(super) fn with_decoded_sentences(
        &self,
        items: &[Candidate],
        best: &Segmentation,
        lattice: Vec<Candidate>,
        tail_empty: bool,
    ) -> Vec<Candidate> {
        let patterns = best.patterns();
        let unfinished = best.incomplete_count() == 1 && best.last_is_partial();
        let corrected = lattice
            .first()
            .is_some_and(|lead| !matches_patterns(&lead.syllables, &patterns));
        let toned = self.sentence_tones(&patterns).iter().any(Option::is_some);
        let too_short = lattice.is_empty() && patterns.len() < ALTERNATE_MIN_SYLLABLES;
        if !tail_empty || unfinished || corrected || toned || too_short {
            return lattice;
        }
        let Some(texts) = self.composed_sentences(&patterns) else {
            return lattice;
        };
        let decoded: Vec<Candidate> = texts
            .into_iter()
            .filter(|text| text.chars().count() == patterns.len())
            .filter(|text| !items.iter().any(|c| c.text == *text))
            .map(|text| Candidate {
                syllables: self.decoded_syllables(&text, &patterns),
                text,
                kind: CandidateKind::Sentence,
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: Vec::new(),
            })
            .collect();
        interleave(lattice, decoded)
    }

    /// 解码器整句的逐字全拼，对齐与上屏学习要用：敲全的音节照用，没敲全的取词库里这个字最常用的那个读音。
    fn decoded_syllables(&self, text: &str, patterns: &[SyllablePattern<'_>]) -> Vec<String> {
        text.chars()
            .zip(patterns)
            .map(|(character, pattern)| {
                if pattern.complete {
                    return pattern.text.to_owned();
                }
                let character = character.to_string();
                self.dictionary
                    .lookup_exact(&[*pattern])
                    .into_iter()
                    .filter(|entry| entry.text == character)
                    .max_by_key(|entry| entry.frequency)
                    .map_or_else(|| pattern.text.to_owned(), |entry| entry.pinyin.to_owned())
            })
            .collect()
    }
}

/// 两边一条隔一条排，词图在前，总数不超过重排池的上限。同一句只留先排到的那条，另一边轮到它时空过去：
/// 解码器的句子跟着自己的名次往后排，不因前面重复就提上来。
fn interleave(lattice: Vec<Candidate>, decoded: Vec<Candidate>) -> Vec<Candidate> {
    let mut merged: Vec<Candidate> = Vec::with_capacity(lattice.len() + decoded.len());
    let rounds = lattice.len().max(decoded.len());
    let (mut lattice, mut decoded) = (lattice.into_iter(), decoded.into_iter());
    for _ in 0..rounds {
        for candidate in [lattice.next(), decoded.next()].into_iter().flatten() {
            if !merged.iter().any(|kept| kept.text == candidate.text) {
                merged.push(candidate);
            }
        }
    }
    merged.truncate(CHOICE_SENTENCE_CANDIDATES);
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence(text: &str) -> Candidate {
        Candidate {
            text: text.to_owned(),
            kind: CandidateKind::Sentence,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        }
    }

    #[test]
    fn repeated_sentences_still_take_their_turn() {
        let list = |texts: &[&str]| texts.iter().map(|t| sentence(t)).collect::<Vec<_>>();
        let merged = interleave(list(&["甲", "乙", "丙"]), list(&["甲", "丁", "丙", "戊"]));
        let texts: Vec<&str> = merged.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["甲", "乙", "丁", "丙", "戊"]);
    }
}
