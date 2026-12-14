//! 整句与生成整句上屏时的词序列对齐：为个人 n-gram 转移学习提供词边界与音节。

use super::super::query::EnglishTail;
use super::super::{CHOICE_SENTENCE_CANDIDATES, Engine, SENTENCE_CANDIDATES};
use crate::candidate::{Candidate, CandidateKind};
use crate::{Segmentation, sentence};

impl Engine {
    /// 整句或纯汉字生成整句对应的词序列，用于上屏时写入个人 n-gram。
    ///
    /// - `CandidateKind::Sentence`：按与查询相同的切分、简拼词图与多路径规模查找匹配路径，
    ///   确保第 2 / 第 3 条备选整句也能完整记入个人 n-gram；若仍未命中但携带等长音节且全为汉字，
    ///   退回按语言模型切词配对音节。
    /// - `CandidateKind::Generated`：仅对纯汉字且字数与当前切分音节数一致的候选按语言模型切词并配对音节；
    ///   夹杂英文的生成句无法逐音节对齐，返回 `None`（仍可记录整段选择记忆）。
    pub(in crate::engine) fn sentence_words(
        &self,
        candidate: &Candidate,
    ) -> Option<Vec<sentence::SentenceWord>> {
        match candidate.kind {
            CandidateKind::Sentence => self.lattice_sentence_words(candidate),
            CandidateKind::Generated => self.generated_sentence_words(candidate),
            _ => None,
        }
    }

    fn lattice_sentence_words(&self, candidate: &Candidate) -> Option<Vec<sentence::SentenceWord>> {
        let raw_scope = self.composition.scope();
        let scope = self.wubi_temp_pinyin(raw_scope).unwrap_or(raw_scope);
        if self.nine_key {
            return self.nine_key_sentence_words(candidate);
        }
        if self.direct_aux_active()
            && let Some(words) = self.direct_aux_sentence_words(scope, &candidate.text)
        {
            return Some(words);
        }
        if !self.zhuyin
            && let Some(tail) = self.split_english_tail(scope)
            && let Some(words) = self.mixed_words(scope, &tail, &candidate.text)
        {
            return Some(words);
        }
        if !self.zhuyin
            && let Some(head) = self.split_english_head(scope)
            && let Some(words) = self.mixed_head_words(scope, &head, &candidate.text)
        {
            return Some(words);
        }
        let wanted = CHOICE_SENTENCE_CANDIDATES.max(SENTENCE_CANDIDATES);
        if let Some(c) = self.active_correction(scope)
            && let Some(words) =
                self.matching_sentence_words(&c.segmentation, false, wanted, &candidate.text)
        {
            return Some(words);
        }
        // 混输：候选的文本可能来自任意一条读法的整句转换，逐条对上就取那条的词序列
        let readings = self.decode_readings(scope);
        if !readings.is_empty() {
            for decoded in &readings {
                let Some(segmentation) = decoded.segmentation() else {
                    continue;
                };
                if let Some(words) =
                    self.matching_sentence_words(&segmentation, true, wanted, &candidate.text)
                {
                    return Some(words);
                }
            }
            return self.segment_han_with_syllables(&candidate.text, &candidate.syllables);
        }
        let found = match self.active_correction(scope) {
            Some(c) => {
                self.matching_sentence_words(&c.segmentation, false, wanted, &candidate.text)
            }
            None => {
                let (segmentations, _) = self.segment_longest_prefix(scope).ok()?;
                let best = self.sentence_segmentation(&segmentations, true)?;
                self.matching_sentence_words(best, true, wanted, &candidate.text)
            }
        };
        found.or_else(|| self.segment_han_with_syllables(&candidate.text, &candidate.syllables))
    }

    fn generated_sentence_words(
        &self,
        candidate: &Candidate,
    ) -> Option<Vec<sentence::SentenceWord>> {
        if candidate.text.is_empty() || !candidate.text.chars().all(sentence::is_han) {
            return None;
        }
        let raw_scope = self.composition.scope();
        let scope = self.wubi_temp_pinyin(raw_scope).unwrap_or(raw_scope);
        let char_count = candidate.text.chars().count();
        let best = if let Some(c) = self.active_correction(scope) {
            c.segmentation
        } else {
            let readings = self.decode_readings(scope);
            if !readings.is_empty() {
                let segs: Vec<Segmentation> = readings
                    .iter()
                    .filter_map(|reading| reading.segmentation())
                    .collect();
                segs.iter()
                    .find(|seg| seg.syllables.len() == char_count)
                    .cloned()
                    .or_else(|| self.sentence_segmentation(&segs, true).cloned())?
            } else {
                let (segmentations, _) = self.segment_longest_prefix(scope).ok()?;
                self.sentence_segmentation(&segmentations, true)?.clone()
            }
        };
        let syllables: Vec<String> = best.syllables.iter().map(|s| s.text.clone()).collect();
        self.segment_han_with_syllables(&candidate.text, &syllables)
    }

    /// 在整句候选路径里按文本匹配词序列：覆盖简拼字节偏移 DAG、带敲错边与原样读法多条路径。
    fn matching_sentence_words(
        &self,
        best: &Segmentation,
        typos: bool,
        wanted: usize,
        text: &str,
    ) -> Option<Vec<sentence::SentenceWord>> {
        if self.is_ambiguous_abbreviated(best) {
            return self
                .abbreviated_lattice_paths(best, wanted)
                .into_iter()
                .find(|p| p.text == text)
                .map(|p| p.words);
        }
        let patterns = best.patterns();
        if let Some(words) = self
            .sentence_paths(&patterns, typos, false, wanted)
            .into_iter()
            .find(|p| p.text == text)
            .map(|p| p.words)
        {
            return Some(words);
        }
        if typos {
            return self
                .sentence_paths(&patterns, false, false, wanted)
                .into_iter()
                .find(|p| p.text == text)
                .map(|p| p.words);
        }
        None
    }

    /// 纯汉字文本按静态语言模型切词，并与等长音节序列逐字对齐为 `SentenceWord`。
    fn segment_han_with_syllables(
        &self,
        text: &str,
        syllables: &[String],
    ) -> Option<Vec<sentence::SentenceWord>> {
        if text.is_empty()
            || !text.chars().all(sentence::is_han)
            || text.chars().count() != syllables.len()
        {
            return None;
        }
        let clauses = sentence::segment_text(text, &*self.language_model)?;
        if clauses.len() != 1 {
            return None;
        }
        let mut offset = 0;
        let mut words = Vec::with_capacity(clauses[0].len());
        for word in clauses.into_iter().next()? {
            let len = word.chars().count();
            if offset + len > syllables.len() {
                return None;
            }
            words.push(sentence::SentenceWord {
                text: word,
                syllables: syllables[offset..offset + len].to_vec(),
                placeholder: false,
            });
            offset += len;
        }
        (offset == syllables.len()).then_some(words)
    }

    /// 头段拼音的转换加上英文尾段，与 `text` 对得上时的词序列。
    fn mixed_words(
        &self,
        scope: &str,
        tail: &EnglishTail,
        text: &str,
    ) -> Option<Vec<sentence::SentenceWord>> {
        let segmentations = self.segment_for_english_tail(&scope[..tail.head_len])?;
        let best = self.sentence_segmentation(&segmentations, true)?;
        let mut conversion = self.convert_sentence_guarded(best, true, false)?;
        conversion.text.push_str(&tail.word);
        if conversion.text != text {
            return None;
        }
        conversion.words.push(sentence::SentenceWord {
            text: tail.word.clone(),
            syllables: vec![scope[tail.head_len..].to_owned()],
            placeholder: false,
        });
        Some(conversion.words)
    }

    /// 英文头加上尾段拼音转换，与 `text` 对得上时的词序列。
    fn mixed_head_words(
        &self,
        scope: &str,
        head: &super::super::query::EnglishHead,
        text: &str,
    ) -> Option<Vec<sentence::SentenceWord>> {
        let segmentations = self.segment_for_english_tail(&scope[head.head_len..])?;
        let best = self.sentence_segmentation(&segmentations, true)?;
        let conversion = self.convert_sentence_guarded(best, true, false)?;
        if format!("{}{}", head.word, conversion.text) != text {
            return None;
        }
        let mut words = Vec::with_capacity(1 + conversion.words.len());
        words.push(sentence::SentenceWord {
            text: head.word.clone(),
            syllables: vec![scope[..head.head_len].to_owned()],
            placeholder: false,
        });
        words.extend(conversion.words);
        Some(words)
    }
}
