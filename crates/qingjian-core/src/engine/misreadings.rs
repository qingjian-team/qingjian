//! 常见错音容错查词与候选插入：按原始读音查错音表、按主词库静态词频排序并压在合法整词之后。

use std::cmp::Reverse;
use std::collections::HashSet;

use qingjian_dictionary::SyllablePattern;

use super::Engine;
use crate::misreading::MisreadingEntry;
use crate::ranking::WORDS_BEFORE_SINGLE_CHARS;
use crate::{Candidate, CandidateKind, Segmentation};

impl Engine {
    /// 开关常见错音容错与候选正音标注（配置 `[general] misreading_correction`，缺省开）。
    pub fn set_misreading_correction(&mut self, enabled: bool) {
        self.misreading_correction = enabled;
        self.invalidate_choice_snapshot();
    }

    /// 常见错音容错与候选正音标注是否开启。
    pub fn misreading_correction(&self) -> bool {
        self.misreading_correction
    }

    /// 拼音侧（全拼 / 双拼）错音容错候选插入：
    /// - 仅整段完整匹配（`tail_empty` 为真）且非注音模式时生效；
    /// - 拼写纠错改写了切分时（如 `tengman` → `fengman`），优先按纠错前的原始切分查错音表，
    ///   避免错音词被拼写纠错吞掉。
    pub(super) fn insert_phonetic_misreadings(
        &self,
        items: &mut Vec<Candidate>,
        segmentations: &[Segmentation],
        raw_segmentations: &[Segmentation],
        tail_empty: bool,
    ) {
        if !self.misreading_correction || self.zhuyin || !tail_empty {
            return;
        }
        let Some(table) = self.misreadings.as_ref() else {
            return;
        };
        let sources = if raw_segmentations.is_empty() {
            segmentations
        } else {
            raw_segmentations
        };
        let mut matched: Vec<&MisreadingEntry> = Vec::new();
        let mut seen_words: HashSet<&str> = HashSet::new();
        for seg in sources {
            if !seg.syllables.iter().all(|s| s.complete) {
                continue;
            }
            let syllables: Vec<&str> = seg.syllables.iter().map(|s| s.text.as_str()).collect();
            for entry in table.lookup_syllables(&syllables) {
                if seen_words.insert(entry.word.as_str()) {
                    matched.push(entry);
                }
            }
        }
        if matched.is_empty() {
            return;
        }
        let syllable_count = matched[0].wrong_syllables.len();
        self.insert_misreading_entries(items, matched, syllable_count);
    }

    /// 九宫格 / 十四键错音容错候选插入：按当前并键键盘码串（含拼音列选定音节）精确查表。
    pub(super) fn insert_nine_key_misreadings(
        &self,
        items: &mut Vec<Candidate>,
        keys: &str,
        tail_empty: bool,
    ) {
        if !self.misreading_correction || !tail_empty {
            return;
        }
        let Some(table) = self.misreadings.as_ref() else {
            return;
        };
        let matched = table.lookup_keypad(self.keypad, keys);
        if matched.is_empty() {
            return;
        }
        let syllable_count = matched[0].wrong_syllables.len();
        self.insert_misreading_entries(items, matched, syllable_count);
    }

    fn insert_misreading_entries(
        &self,
        items: &mut Vec<Candidate>,
        entries: Vec<&MisreadingEntry>,
        syllable_count: usize,
    ) {
        // 按同一读音命中或用户自定义的词原样留着。拼写纠错、模糊音已经排到错音候选该在的位置之前的，留在原位只加标注：
        // 撤掉重插会把它往后挪。排在后面的（如 `bisai` 拆成 `bi s…` 捞到、沉在单字后的 `鼻塞`）换成带标注的那条。
        let ahead = misreading_insert_pos(items, syllable_count);
        let mut unique: Vec<&MisreadingEntry> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for entry in entries {
            let exact = items.iter().any(|c| {
                c.text == entry.word
                    && (matches!(c.kind, CandidateKind::Custom(_))
                        || c.syllables == entry.wrong_syllables)
            });
            if exact || !seen.insert(entry.word.as_str()) {
                continue;
            }
            match items[..ahead].iter_mut().find(|c| c.text == entry.word) {
                Some(leading) => {
                    if leading.kind == CandidateKind::Chinese {
                        leading.misreading = entry.marks.clone();
                    }
                }
                None => unique.push(entry),
            }
        }
        if unique.is_empty() {
            return;
        }
        let promoted: HashSet<&str> = unique.iter().map(|e| e.word.as_str()).collect();
        items.retain(|c| !promoted.contains(c.text.as_str()));
        // 同错音对应多词（如 `bi sai` → 鼻塞 / 闭塞）按主词库静态词频降序排，平手按词文本稳定排序
        unique.sort_by_key(|entry| (Reverse(self.misreading_word_frequency(entry)), &entry.word));
        let candidates: Vec<Candidate> = unique
            .into_iter()
            .map(|entry| Candidate {
                text: entry.word.clone(),
                kind: CandidateKind::Chinese,
                syllables: entry.wrong_syllables.clone(),
                reading: None,
                translation: None,
                aux_code: None,
                comment: None,
                misreading: entry.marks.clone(),
            })
            .collect();
        let position = misreading_insert_pos(items, syllable_count);
        items.splice(position..position, candidates);
    }

    /// 查错音条目的正词在主词库中的静态词频，用于多词撞同错音时的自然排序。
    fn misreading_word_frequency(&self, entry: &MisreadingEntry) -> u32 {
        let patterns: Vec<SyllablePattern<'_>> = entry
            .correct_syllables
            .iter()
            .map(|s| SyllablePattern {
                text: s.as_str(),
                complete: true,
            })
            .collect();
        self.dictionary
            .lookup_exact(&patterns)
            .into_iter()
            .filter(|hit| hit.text == entry.word)
            .map(|hit| hit.frequency)
            .max()
            .unwrap_or(0)
    }
}

/// 计算错音候选的插入位置：
/// - 若存在合法全匹配整词（`Chinese` 且音节数一致），插在首页合法整词之后（最多让出 `WORDS_BEFORE_SINGLE_CHARS` 个）；
/// - 若词库无合法整词（仅拼接整句或拼写纠错候选），插在第 2 位（下标 1），绝不抢占第 1 位。
fn misreading_insert_pos(items: &[Candidate], syllable_count: usize) -> usize {
    if items.is_empty() {
        return 0;
    }
    let mut cursor = 0;
    while items.get(cursor).is_some_and(|c| {
        matches!(
            c.kind,
            CandidateKind::English | CandidateKind::Sentence | CandidateKind::Generated
        )
    }) {
        cursor += 1;
    }
    let mut exact_words = 0;
    let mut exact_end = cursor;
    while exact_words < WORDS_BEFORE_SINGLE_CHARS
        && items.get(exact_end).is_some_and(|c| {
            c.kind == CandidateKind::Chinese
                && !c.is_misreading()
                && c.syllables.len() == syllable_count
        })
    {
        exact_words += 1;
        exact_end += 1;
    }
    if exact_words > 0 {
        exact_end
    } else {
        1.min(items.len())
    }
}
